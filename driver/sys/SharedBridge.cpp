#include "SharedBridge.h"

static EndpointBridge g_Endpoints[SONICCORE_EP_COUNT];
static volatile LONG g_BridgeInitialized = 0;

void* __cdecl operator new(size_t size, POOL_FLAGS flags, ULONG tag) {
    return ExAllocatePool2(flags, size, tag);
}

void* __cdecl operator new[](size_t size, POOL_FLAGS flags, ULONG tag) {
    return ExAllocatePool2(flags, size, tag);
}

void __cdecl operator delete(void* ptr, size_t) noexcept {
    if (ptr) {
        ExFreePoolWithTag(ptr, SONICCORE_POOL_TAG);
    }
}

void __cdecl operator delete[](void* ptr, size_t) noexcept {
    if (ptr) {
        ExFreePoolWithTag(ptr, SONICCORE_POOL_TAG);
    }
}

static uint32_t MaxChannelsForEndpoint(SonicCoreEndpointId ep) {
    switch (ep) {
    case SONICCORE_EP_GAME:
    case SONICCORE_EP_MEDIA:
    case SONICCORE_EP_AUX:
        return 8;
    case SONICCORE_EP_CHAT:
    case SONICCORE_EP_MIC:
    default:
        return 2;
    }
}

NTSTATUS BridgeInitialize() {
    if (InterlockedCompareExchange(&g_BridgeInitialized, 1, 0) != 0) {
        return STATUS_SUCCESS;
    }

    for (int i = 0; i < SONICCORE_EP_COUNT; ++i) {
        EndpointBridge* b = &g_Endpoints[i];
        RtlZeroMemory(b, sizeof(*b));
        KeInitializeSpinLock(&b->lock);
        b->max_channels = MaxChannelsForEndpoint((SonicCoreEndpointId)i);
        b->sample_rate = (i == SONICCORE_EP_CHAT || i == SONICCORE_EP_MIC) ? 48000 : 96000;
        b->channels = (i == SONICCORE_EP_GAME) ? 8 : 2;
        b->stream_format = SONICCORE_FMT_PCM24_IN32;
        b->ring_format = SONICCORE_FMT_PCM32;
        b->topo_volume_db_q16 = 0;
        b->topo_muted = 0;

        SIZE_T ringBytes = (SIZE_T)SONICCORE_RING_CAPACITY_FRAMES * b->max_channels * sizeof(uint32_t);
        b->ring = (uint32_t*)ExAllocatePool2(POOL_FLAG_NON_PAGED, ringBytes, SONICCORE_POOL_TAG);
        if (!b->ring) {
            BridgeShutdown();
            return STATUS_INSUFFICIENT_RESOURCES;
        }
        RtlZeroMemory(b->ring, ringBytes);
    }

    return STATUS_SUCCESS;
}

VOID BridgeShutdown() {
    for (int i = 0; i < SONICCORE_EP_COUNT; ++i) {
        if (g_Endpoints[i].ring) {
            ExFreePoolWithTag(g_Endpoints[i].ring, SONICCORE_POOL_TAG);
            g_Endpoints[i].ring = nullptr;
        }
    }
    InterlockedExchange(&g_BridgeInitialized, 0);
}

VOID BridgeSetStreamState(
    SonicCoreEndpointId ep,
    BOOLEAN active,
    uint32_t sample_rate,
    uint16_t channels,
    uint16_t sample_format
) {
    if (ep < 0 || ep >= SONICCORE_EP_COUNT) return;
    EndpointBridge* b = &g_Endpoints[ep];

    KLOCK_QUEUE_HANDLE lqh;
    KeAcquireInStackQueuedSpinLock(&b->lock, &lqh);
    uint32_t was_active = b->active;
    b->active = active ? 1 : 0;
    if (!was_active && active) {
        b->xruns = 0;
        b->total_frames = 0;
    }
    if (sample_rate > 0) b->sample_rate = sample_rate;
    if (channels > 0) b->channels = channels;
    if (sample_format != SONICCORE_FMT_NONE) {
        b->stream_format = sample_format;
        b->ring_format = (uint16_t)((sample_format == SONICCORE_FMT_FLOAT32) ? SONICCORE_FMT_FLOAT32 : SONICCORE_FMT_PCM32);
    }
    if (!active) {
        b->read_frame = 0;
        b->write_frame = 0;
        b->fill_frames = 0;
    }
    KeReleaseInStackQueuedSpinLock(&lqh);
}

VOID BridgeSetTopologyVolume(SonicCoreEndpointId ep, LONG volume_db_q16) {
    if (ep < 0 || ep >= SONICCORE_EP_COUNT) return;
    InterlockedExchange((volatile LONG*)&g_Endpoints[ep].topo_volume_db_q16, volume_db_q16);
}

LONG BridgeGetTopologyVolume(SonicCoreEndpointId ep) {
    if (ep < 0 || ep >= SONICCORE_EP_COUNT) return 0;
    return InterlockedCompareExchange((volatile LONG*)&g_Endpoints[ep].topo_volume_db_q16, 0, 0);
}

VOID BridgeSetTopologyMute(SonicCoreEndpointId ep, BOOL muted) {
    if (ep < 0 || ep >= SONICCORE_EP_COUNT) return;
    InterlockedExchange((volatile LONG*)&g_Endpoints[ep].topo_muted, muted ? 1 : 0);
}

BOOL BridgeGetTopologyMute(SonicCoreEndpointId ep) {
    if (ep < 0 || ep >= SONICCORE_EP_COUNT) return FALSE;
    return InterlockedCompareExchange((volatile LONG*)&g_Endpoints[ep].topo_muted, 0, 0) != 0;
}

VOID BridgePushRenderBytes(
    SonicCoreEndpointId ep,
    const uint8_t* src,
    ULONG byte_count,
    uint16_t channels,
    uint16_t bytes_per_sample,
    uint16_t sample_format
) {
    if (ep < 0 || ep >= SONICCORE_EP_MIC || !src || byte_count == 0 || channels == 0 || bytes_per_sample == 0) {
        return;
    }
    EndpointBridge* b = &g_Endpoints[ep];
    if (!b->ring) return;

    const ULONG frame_bytes = (ULONG)channels * (ULONG)bytes_per_sample;
    if (frame_bytes == 0) return;
    const uint32_t frames = (uint32_t)(byte_count / frame_bytes);
    if (frames == 0) return;

    const uint32_t store_ch = (channels <= b->max_channels) ? channels : (uint16_t)b->max_channels;
    const uint16_t stored_fmt = (uint16_t)((sample_format == SONICCORE_FMT_FLOAT32)
        ? SONICCORE_FMT_FLOAT32
        : SONICCORE_FMT_PCM32);

    KLOCK_QUEUE_HANDLE lqh;
    KeAcquireInStackQueuedSpinLockAtDpcLevel(&b->lock, &lqh);

    b->channels = (uint16_t)store_ch;
    b->stream_format = sample_format;
    b->ring_format = stored_fmt;

    for (uint32_t f = 0; f < frames; ++f) {
        if (b->fill_frames >= SONICCORE_RING_CAPACITY_FRAMES) {
            // Overwrite oldest frame on overrun so latency never grows
            b->read_frame = (b->read_frame + 1) % SONICCORE_RING_CAPACITY_FRAMES;
            b->fill_frames--;
            b->xruns++;
        }

        uint32_t* dst = &b->ring[b->write_frame * b->max_channels];
        const uint8_t* fptr = src + (SIZE_T)f * frame_bytes;

        if (bytes_per_sample == 2) {
            const int16_t* s16 = (const int16_t*)fptr;
            for (uint32_t c = 0; c < store_ch; ++c) {
                dst[c] = (uint32_t)(((int32_t)s16[c]) << 16);
            }
        } else if (bytes_per_sample == 4) {
            const uint32_t* s32 = (const uint32_t*)fptr;
            for (uint32_t c = 0; c < store_ch; ++c) {
                dst[c] = s32[c];
            }
        } else {
            for (uint32_t c = 0; c < store_ch; ++c) {
                dst[c] = 0;
            }
        }

        b->write_frame = (b->write_frame + 1) % SONICCORE_RING_CAPACITY_FRAMES;
        b->fill_frames++;
        b->total_frames++;
    }

    KeReleaseInStackQueuedSpinLockFromDpcLevel(&lqh);
}

VOID BridgePopCaptureBytes(
    SonicCoreEndpointId ep,
    uint8_t* dst,
    ULONG byte_count,
    uint16_t channels,
    uint16_t bytes_per_sample,
    uint16_t sample_format
) {
    if (!dst || byte_count == 0 || channels == 0 || bytes_per_sample == 0) {
        return;
    }
    if (ep != SONICCORE_EP_MIC) {
        RtlZeroMemory(dst, byte_count);
        return;
    }

    EndpointBridge* b = &g_Endpoints[ep];
    if (!b->ring) {
        RtlZeroMemory(dst, byte_count);
        return;
    }

    const ULONG frame_bytes = (ULONG)channels * (ULONG)bytes_per_sample;
    if (frame_bytes == 0) {
        RtlZeroMemory(dst, byte_count);
        return;
    }
    const uint32_t frames = (uint32_t)(byte_count / frame_bytes);
    const uint32_t max_ch = b->max_channels;

    KLOCK_QUEUE_HANDLE lqh;
    KeAcquireInStackQueuedSpinLockAtDpcLevel(&b->lock, &lqh);

    for (uint32_t f = 0; f < frames; ++f) {
        uint8_t* fptr = dst + (SIZE_T)f * frame_bytes;
        if (b->fill_frames == 0) {
            RtlZeroMemory(fptr, frame_bytes);
            b->xruns++;
            continue;
        }

        const uint32_t* src = &b->ring[b->read_frame * max_ch];
        const uint16_t ring_fmt = b->ring_format;

        if (bytes_per_sample == 2) {
            int16_t* d16 = (int16_t*)fptr;
            if (ring_fmt == SONICCORE_FMT_PCM32 || ring_fmt == SONICCORE_FMT_PCM24_IN32) {
                for (uint16_t c = 0; c < channels; ++c) {
                    uint32_t sc = (c < max_ch) ? c : 0;
                    d16[c] = (int16_t)(((int32_t)src[sc]) >> 16);
                }
            } else {
                // Format mismatch safeguard: emit silence without FPU conversion in DPC
                RtlZeroMemory(fptr, frame_bytes);
            }
        } else if (bytes_per_sample == 4) {
            uint32_t* d32 = (uint32_t*)fptr;
            if ((sample_format == SONICCORE_FMT_FLOAT32 && ring_fmt == SONICCORE_FMT_FLOAT32) ||
                (sample_format != SONICCORE_FMT_FLOAT32 && ring_fmt != SONICCORE_FMT_FLOAT32)) {
                for (uint16_t c = 0; c < channels; ++c) {
                    uint32_t sc = (c < max_ch) ? c : 0;
                    d32[c] = src[sc];
                }
            } else {
                RtlZeroMemory(fptr, frame_bytes);
            }
        } else {
            RtlZeroMemory(fptr, frame_bytes);
        }

        b->read_frame = (b->read_frame + 1) % SONICCORE_RING_CAPACITY_FRAMES;
        b->fill_frames--;
        b->total_frames++;
    }

    KeReleaseInStackQueuedSpinLockFromDpcLevel(&lqh);
}

static VOID FillEndpointStatus(SONICCORE_ENDPOINT_STATUS* out, int idx) {
    EndpointBridge* b = &g_Endpoints[idx];
    KLOCK_QUEUE_HANDLE lqh;
    KeAcquireInStackQueuedSpinLock(&b->lock, &lqh);
    out->active = b->active;
    out->sample_rate = b->sample_rate;
    out->channels = b->channels;
    out->sample_format = (idx == SONICCORE_EP_MIC) ? b->stream_format : b->ring_format;
    out->ring_fill_frames = b->fill_frames;
    out->ring_capacity_frames = SONICCORE_RING_CAPACITY_FRAMES;
    out->total_frames = b->total_frames;
    out->xruns = b->xruns;
    out->topo_volume_db_q16 = b->topo_volume_db_q16;
    out->topo_muted = b->topo_muted;
    KeReleaseInStackQueuedSpinLock(&lqh);
}

static uint32_t PopRenderFramesToUser(
    SonicCoreEndpointId ep,
    uint32_t* dst,
    uint32_t max_frames,
    uint32_t dst_stride_channels,
    SONICCORE_ENDPOINT_STATUS* out_status
) {
    EndpointBridge* b = &g_Endpoints[ep];
    if (!b->ring) return 0;
    if (max_frames > SONICCORE_EXCHANGE_MAX_FRAMES) {
        max_frames = SONICCORE_EXCHANGE_MAX_FRAMES;
    }

    KLOCK_QUEUE_HANDLE lqh;
    KeAcquireInStackQueuedSpinLock(&b->lock, &lqh);

    uint32_t to_read = (b->fill_frames < max_frames) ? b->fill_frames : max_frames;
    uint32_t ch = b->channels;
    if (ch == 0) ch = 2;
    if (ch > dst_stride_channels) ch = dst_stride_channels;
    if (ch > b->max_channels) ch = b->max_channels;

    for (uint32_t f = 0; f < to_read; ++f) {
        const uint32_t* src = &b->ring[b->read_frame * b->max_channels];
        uint32_t* out = &dst[f * ch];
        for (uint32_t c = 0; c < ch; ++c) {
            out[c] = src[c];
        }
        b->read_frame = (b->read_frame + 1) % SONICCORE_RING_CAPACITY_FRAMES;
        b->fill_frames--;
    }

    if (out_status) {
        out_status->active = b->active;
        out_status->sample_rate = b->sample_rate;
        out_status->channels = (uint16_t)ch;
        out_status->sample_format = b->ring_format;
        out_status->ring_fill_frames = b->fill_frames;
        out_status->ring_capacity_frames = SONICCORE_RING_CAPACITY_FRAMES;
        out_status->total_frames = b->total_frames;
        out_status->xruns = b->xruns;
        out_status->topo_volume_db_q16 = b->topo_volume_db_q16;
        out_status->topo_muted = b->topo_muted;
    }

    KeReleaseInStackQueuedSpinLock(&lqh);
    return to_read;
}

static VOID PushMicFramesFromUser(
    uint32_t mic_frames,
    uint32_t mic_channels,
    uint32_t mic_sample_format,
    const uint32_t* mic_data
) {
    if (mic_frames == 0 || !mic_data) return;
    if (mic_frames > SONICCORE_EXCHANGE_MAX_FRAMES) {
        mic_frames = SONICCORE_EXCHANGE_MAX_FRAMES;
    }
    if (mic_channels == 0) mic_channels = 1;
    if (mic_channels > 2) mic_channels = 2;

    EndpointBridge* b = &g_Endpoints[SONICCORE_EP_MIC];
    if (!b->ring || !b->active) return;

    KLOCK_QUEUE_HANDLE lqh;
    KeAcquireInStackQueuedSpinLock(&b->lock, &lqh);

    b->ring_format = (uint16_t)mic_sample_format;
    for (uint32_t f = 0; f < mic_frames; ++f) {
        if (b->fill_frames >= SONICCORE_RING_CAPACITY_FRAMES) {
            b->read_frame = (b->read_frame + 1) % SONICCORE_RING_CAPACITY_FRAMES;
            b->fill_frames--;
            b->xruns++;
        }
        uint32_t* dst = &b->ring[b->write_frame * b->max_channels];
        const uint32_t* src = &mic_data[f * mic_channels];
        dst[0] = src[0];
        dst[1] = (mic_channels >= 2) ? src[1] : src[0];
        b->write_frame = (b->write_frame + 1) % SONICCORE_RING_CAPACITY_FRAMES;
        b->fill_frames++;
    }

    KeReleaseInStackQueuedSpinLock(&lqh);
}

NTSTATUS BridgeHandleDeviceControl(PIRP Irp) {
    PIO_STACK_LOCATION irpSp = IoGetCurrentIrpStackLocation(Irp);
    ULONG code = irpSp->Parameters.DeviceIoControl.IoControlCode;
    ULONG inLen = irpSp->Parameters.DeviceIoControl.InputBufferLength;
    ULONG outLen = irpSp->Parameters.DeviceIoControl.OutputBufferLength;

    if (code == IOCTL_SONICCORE_GET_STATUS) {
        if (outLen < sizeof(SONICCORE_STATUS_RESPONSE)) {
            Irp->IoStatus.Information = 0;
            return STATUS_BUFFER_TOO_SMALL;
        }
        SONICCORE_STATUS_RESPONSE* resp = (SONICCORE_STATUS_RESPONSE*)Irp->AssociatedIrp.SystemBuffer;
        RtlZeroMemory(resp, sizeof(*resp));
        resp->abi_version = SONICCORE_ABI_VERSION;
        resp->driver_ready = 1;
        for (int i = 0; i < SONICCORE_EP_COUNT; ++i) {
            FillEndpointStatus(&resp->endpoints[i], i);
        }
        Irp->IoStatus.Information = sizeof(SONICCORE_STATUS_RESPONSE);
        return STATUS_SUCCESS;
    }

    if (code == IOCTL_SONICCORE_EXCHANGE_AUDIO) {
        if (inLen < sizeof(SONICCORE_EXCHANGE_REQUEST) || outLen < sizeof(SONICCORE_EXCHANGE_RESPONSE)) {
            Irp->IoStatus.Information = 0;
            return STATUS_BUFFER_TOO_SMALL;
        }

        // SystemBuffer is shared for input and output under METHOD_BUFFERED.
        // Extract all input fields and push mic frames BEFORE writing response!
        SONICCORE_EXCHANGE_REQUEST* req = (SONICCORE_EXCHANGE_REQUEST*)Irp->AssociatedIrp.SystemBuffer;
        if (req->abi_version != SONICCORE_ABI_VERSION) {
            Irp->IoStatus.Information = 0;
            return STATUS_INVALID_PARAMETER;
        }

        uint32_t max_read[4];
        for (int i = 0; i < 4; ++i) {
            max_read[i] = req->max_read_frames[i];
        }

        if (req->mic_frames > 0) {
            PushMicFramesFromUser(
                req->mic_frames,
                req->mic_channels,
                req->mic_sample_format,
                req->mic_data
            );
        }

        SONICCORE_EXCHANGE_RESPONSE* resp = (SONICCORE_EXCHANGE_RESPONSE*)Irp->AssociatedIrp.SystemBuffer;
        resp->abi_version = SONICCORE_ABI_VERSION;
        resp->read_frames[0] = PopRenderFramesToUser(SONICCORE_EP_GAME, resp->game_data, max_read[0], 8, &resp->endpoints[0]);
        resp->read_frames[1] = PopRenderFramesToUser(SONICCORE_EP_CHAT, resp->chat_data, max_read[1], 2, &resp->endpoints[1]);
        resp->read_frames[2] = PopRenderFramesToUser(SONICCORE_EP_MEDIA, resp->media_data, max_read[2], 8, &resp->endpoints[2]);
        resp->read_frames[3] = PopRenderFramesToUser(SONICCORE_EP_AUX, resp->aux_data, max_read[3], 8, &resp->endpoints[3]);
        FillEndpointStatus(&resp->endpoints[SONICCORE_EP_MIC], SONICCORE_EP_MIC);

        Irp->IoStatus.Information = sizeof(SONICCORE_EXCHANGE_RESPONSE);
        return STATUS_SUCCESS;
    }

    Irp->IoStatus.Information = 0;
    return STATUS_INVALID_DEVICE_REQUEST;
}
