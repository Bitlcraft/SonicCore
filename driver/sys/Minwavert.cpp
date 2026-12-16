#include "Minwavert.h"
#include "SharedBridge.h"

static const GUID g_WaveCategoriesRender[] = {
    STATIC_KSCATEGORY_AUDIO,
    STATIC_KSCATEGORY_RENDER,
    STATIC_KSCATEGORY_REALTIME
};

static const GUID g_WaveCategoriesCapture[] = {
    STATIC_KSCATEGORY_AUDIO,
    STATIC_KSCATEGORY_CAPTURE,
    STATIC_KSCATEGORY_REALTIME
};

static ULONG ChannelMaskForCount(ULONG ch) {
    switch (ch) {
    case 1: return KSAUDIO_SPEAKER_MONO;
    case 2: return KSAUDIO_SPEAKER_STEREO;
    case 4: return KSAUDIO_SPEAKER_QUAD;
    case 6: return KSAUDIO_SPEAKER_5POINT1_SURROUND;
    case 8: return KSAUDIO_SPEAKER_7POINT1_SURROUND;
    default: return KSAUDIO_SPEAKER_STEREO;
    }
}

static NTSTATUS ParseWaveFormat(
    _In_ PKSDATAFORMAT DataFormat,
    _In_ ULONG MaxChannels,
    _Out_ uint32_t* SampleRate,
    _Out_ uint16_t* Channels,
    _Out_ uint16_t* BitsPerSample,
    _Out_ uint16_t* ValidBits,
    _Out_ uint16_t* SampleFormat
) {
    if (!DataFormat || DataFormat->FormatSize < sizeof(KSDATAFORMAT)) {
        return STATUS_INVALID_PARAMETER;
    }
    if (!IsEqualGUIDAligned(DataFormat->MajorFormat, KSDATAFORMAT_TYPE_AUDIO) ||
        !IsEqualGUIDAligned(DataFormat->Specifier, KSDATAFORMAT_SPECIFIER_WAVEFORMATEX)) {
        return STATUS_INVALID_PARAMETER;
    }
    if (DataFormat->FormatSize < sizeof(KSDATAFORMAT_WAVEFORMATEX)) {
        return STATUS_INVALID_PARAMETER;
    }

    PKSDATAFORMAT_WAVEFORMATEX wf = (PKSDATAFORMAT_WAVEFORMATEX)DataFormat;
    const WAVEFORMATEX* wfx = &wf->WaveFormatEx;

    if (wfx->nSamplesPerSec < 44100 || wfx->nSamplesPerSec > 96000) {
        return STATUS_INVALID_PARAMETER;
    }
    if (wfx->nChannels == 0 || wfx->nChannels > MaxChannels) {
        return STATUS_INVALID_PARAMETER;
    }

    uint16_t validBits = wfx->wBitsPerSample;
    uint16_t fmt = SONICCORE_FMT_NONE;

    if (wfx->wFormatTag == WAVE_FORMAT_PCM) {
        if (wfx->wBitsPerSample == 16) fmt = SONICCORE_FMT_PCM16;
        else if (wfx->wBitsPerSample == 32) fmt = SONICCORE_FMT_PCM32;
        else return STATUS_INVALID_PARAMETER;
    } else if (wfx->wFormatTag == WAVE_FORMAT_IEEE_FLOAT) {
        if (wfx->wBitsPerSample == 32) fmt = SONICCORE_FMT_FLOAT32;
        else return STATUS_INVALID_PARAMETER;
    } else if (wfx->wFormatTag == WAVE_FORMAT_EXTENSIBLE &&
               DataFormat->FormatSize >= sizeof(KSDATAFORMAT_WAVEFORMATEXTENSIBLE)) {
        PKSDATAFORMAT_WAVEFORMATEXTENSIBLE wfe = (PKSDATAFORMAT_WAVEFORMATEXTENSIBLE)DataFormat;
        validBits = wfe->WaveFormatExt.Samples.wValidBitsPerSample;
        if (IsEqualGUIDAligned(wfe->WaveFormatExt.SubFormat, KSDATAFORMAT_SUBTYPE_IEEE_FLOAT)) {
            if (wfx->wBitsPerSample == 32) fmt = SONICCORE_FMT_FLOAT32;
            else return STATUS_INVALID_PARAMETER;
        } else if (IsEqualGUIDAligned(wfe->WaveFormatExt.SubFormat, KSDATAFORMAT_SUBTYPE_PCM)) {
            if (wfx->wBitsPerSample == 16) fmt = SONICCORE_FMT_PCM16;
            else if (wfx->wBitsPerSample == 32 && validBits == 24) fmt = SONICCORE_FMT_PCM24_IN32;
            else if (wfx->wBitsPerSample == 32) fmt = SONICCORE_FMT_PCM32;
            else return STATUS_INVALID_PARAMETER;
        } else {
            return STATUS_INVALID_PARAMETER;
        }
    } else {
        return STATUS_INVALID_PARAMETER;
    }

    *SampleRate = wfx->nSamplesPerSec;
    *Channels = wfx->nChannels;
    *BitsPerSample = wfx->wBitsPerSample;
    *ValidBits = validBits;
    *SampleFormat = fmt;
    return STATUS_SUCCESS;
}

// ============================================================================
// CSonicCoreWaveRTStream
// ============================================================================

CSonicCoreWaveRTStream::CSonicCoreWaveRTStream(PUNKNOWN pUnknownOuter)
    : CUnknown(pUnknownOuter)
    , m_Miniport(nullptr)
    , m_PortStream(nullptr)
    , m_EndpointId(SONICCORE_EP_GAME)
    , m_Capture(FALSE)
    , m_Timer(nullptr)
    , m_Running(FALSE)
    , m_DmaMdl(nullptr)
    , m_DmaBuffer(nullptr)
    , m_BufferSize(0)
    , m_NotificationCount(0)
    , m_SampleRate(48000)
    , m_Channels(2)
    , m_BitsPerSample(32)
    , m_ValidBits(32)
    , m_BytesPerSample(4)
    , m_SampleFormat(SONICCORE_FMT_FLOAT32)
    , m_BlockAlign(8)
    , m_ByteRate(384000)
    , m_AccumBytes(0)
    , m_LastTransferPos(0)
    , m_CurrentPos(0)
    , m_LastNotifyBucket(0)
    , m_State(KSSTATE_STOP)
    , m_NotifyEventCount(0)
{
    KeInitializeSpinLock(&m_Lock);
    m_StartQpc.QuadPart = 0;
    m_QpcFreq.QuadPart = 10000000;
    RtlZeroMemory(m_NotifyEvents, sizeof(m_NotifyEvents));
}

CSonicCoreWaveRTStream::~CSonicCoreWaveRTStream() {
    if (m_Timer) {
        ExDeleteTimer(m_Timer, TRUE, TRUE, nullptr);
        m_Timer = nullptr;
    }

    BridgeSetStreamState(m_EndpointId, FALSE, m_SampleRate, m_Channels, m_SampleFormat);

    if (m_DmaMdl) {
        if (m_DmaBuffer && m_PortStream) {
            m_PortStream->UnmapAllocatedPages(m_DmaBuffer, m_DmaMdl);
            m_DmaBuffer = nullptr;
        }
        if (m_PortStream) {
            m_PortStream->FreePagesFromMdl(m_DmaMdl);
        }
        m_DmaMdl = nullptr;
    }

    if (m_PortStream) {
        m_PortStream->Release();
        m_PortStream = nullptr;
    }
    if (m_Miniport) {
        m_Miniport->Release();
        m_Miniport = nullptr;
    }
}

STDMETHODIMP_(NTSTATUS) CSonicCoreWaveRTStream::NonDelegatingQueryInterface(
    _In_ REFIID Interface,
    _COM_Outptr_ PVOID* Object
) {
    if (!Object) return STATUS_INVALID_PARAMETER;
    if (IsEqualGUIDAligned(Interface, IID_IUnknown)) {
        *Object = PVOID(PUNKNOWN(PMINIPORTWAVERTSTREAMNOTIFICATION(this)));
    } else if (IsEqualGUIDAligned(Interface, IID_IMiniportWaveRTStream)) {
        *Object = PVOID(PMINIPORTWAVERTSTREAM(PMINIPORTWAVERTSTREAMNOTIFICATION(this)));
    } else if (IsEqualGUIDAligned(Interface, IID_IMiniportWaveRTStreamNotification)) {
        *Object = PVOID(PMINIPORTWAVERTSTREAMNOTIFICATION(this));
    } else {
        *Object = nullptr;
        return STATUS_INVALID_PARAMETER;
    }
    PUNKNOWN(*Object)->AddRef();
    return STATUS_SUCCESS;
}

NTSTATUS CSonicCoreWaveRTStream::Init(
    _In_ CSonicCoreWaveRT* Miniport,
    _In_ PPORTWAVERTSTREAM PortStream,
    _In_ SonicCoreEndpointId EndpointId,
    _In_ BOOLEAN Capture,
    _In_ PKSDATAFORMAT DataFormat
) {
    if (!Miniport || !PortStream || !DataFormat) {
        return STATUS_INVALID_PARAMETER;
    }

    m_Miniport = Miniport;
    m_Miniport->AddRef();
    m_PortStream = PortStream;
    m_PortStream->AddRef();
    m_EndpointId = EndpointId;
    m_Capture = Capture;

    NTSTATUS status = SetFormat(DataFormat);
    if (!NT_SUCCESS(status)) {
        return status;
    }

    m_Timer = ExAllocateTimer(TimerCallback, this, EX_TIMER_HIGH_RESOLUTION);
    if (!m_Timer) {
        m_Timer = ExAllocateTimer(TimerCallback, this, 0);
    }
    if (!m_Timer) {
        return STATUS_INSUFFICIENT_RESOURCES;
    }

    KeQueryPerformanceCounter(&m_QpcFreq);
    return STATUS_SUCCESS;
}

STDMETHODIMP_(NTSTATUS) CSonicCoreWaveRTStream::SetFormat(_In_ PKSDATAFORMAT DataFormat) {
    ULONG maxCh = (m_EndpointId == SONICCORE_EP_CHAT || m_EndpointId == SONICCORE_EP_MIC) ? 2 : 8;
    uint32_t sr = 0;
    uint16_t ch = 0, bps = 0, vbits = 0, fmt = 0;

    NTSTATUS status = ParseWaveFormat(DataFormat, maxCh, &sr, &ch, &bps, &vbits, &fmt);
    if (!NT_SUCCESS(status)) return status;

    KLOCK_QUEUE_HANDLE lqh;
    KeAcquireInStackQueuedSpinLock(&m_Lock, &lqh);
    m_SampleRate = sr;
    m_Channels = ch;
    m_BitsPerSample = bps;
    m_ValidBits = vbits;
    m_BytesPerSample = bps / 8;
    m_SampleFormat = fmt;
    m_BlockAlign = (ULONG)ch * (ULONG)m_BytesPerSample;
    m_ByteRate = sr * m_BlockAlign;
    KeReleaseInStackQueuedSpinLock(&lqh);

    return STATUS_SUCCESS;
}

ULONG CSonicCoreWaveRTStream::ComputeCurrentPositionLocked() {
    if (!m_BufferSize || m_BlockAlign == 0) return 0;
    if (!m_Running) return m_CurrentPos % m_BufferSize;

    LARGE_INTEGER now = KeQueryPerformanceCounter(nullptr);
    LONGLONG elapsedTicks = now.QuadPart - m_StartQpc.QuadPart;
    if (elapsedTicks < 0) elapsedTicks = 0;

    ULONGLONG elapsedBytes = ((ULONGLONG)elapsedTicks * (ULONGLONG)m_ByteRate) / (ULONGLONG)m_QpcFreq.QuadPart;
    elapsedBytes -= (elapsedBytes % m_BlockAlign);

    ULONGLONG total = ((ULONGLONG)m_AccumBytes + elapsedBytes) % (ULONGLONG)m_BufferSize;
    return (ULONG)total;
}

VOID CSonicCoreWaveRTStream::OnTimerTick() {
    KLOCK_QUEUE_HANDLE lqh;
    KeAcquireInStackQueuedSpinLockAtDpcLevel(&m_Lock, &lqh);

    if (!m_Running || !m_DmaBuffer || m_BufferSize == 0) {
        KeReleaseInStackQueuedSpinLockFromDpcLevel(&lqh);
        return;
    }

    ULONG newPos = ComputeCurrentPositionLocked();
    if (newPos != m_LastTransferPos) {
        if (newPos > m_LastTransferPos) {
            ULONG len = newPos - m_LastTransferPos;
            if (m_Capture) {
                BridgePopCaptureBytes(m_EndpointId, m_DmaBuffer + m_LastTransferPos, len,
                    m_Channels, m_BytesPerSample, m_SampleFormat);
            } else {
                BridgePushRenderBytes(m_EndpointId, m_DmaBuffer + m_LastTransferPos, len,
                    m_Channels, m_BytesPerSample, m_SampleFormat);
            }
        } else {
            ULONG len1 = m_BufferSize - m_LastTransferPos;
            ULONG len2 = newPos;
            if (len1 > 0) {
                if (m_Capture) {
                    BridgePopCaptureBytes(m_EndpointId, m_DmaBuffer + m_LastTransferPos, len1,
                        m_Channels, m_BytesPerSample, m_SampleFormat);
                } else {
                    BridgePushRenderBytes(m_EndpointId, m_DmaBuffer + m_LastTransferPos, len1,
                        m_Channels, m_BytesPerSample, m_SampleFormat);
                }
            }
            if (len2 > 0) {
                if (m_Capture) {
                    BridgePopCaptureBytes(m_EndpointId, m_DmaBuffer, len2,
                        m_Channels, m_BytesPerSample, m_SampleFormat);
                } else {
                    BridgePushRenderBytes(m_EndpointId, m_DmaBuffer, len2,
                        m_Channels, m_BytesPerSample, m_SampleFormat);
                }
            }
        }

        m_LastTransferPos = newPos;
        m_CurrentPos = newPos;

        if (m_NotificationCount > 0 && m_NotifyEventCount > 0) {
            ULONG bucket = (ULONG)(((ULONGLONG)newPos * (ULONGLONG)m_NotificationCount) / (ULONGLONG)m_BufferSize);
            if (bucket != m_LastNotifyBucket) {
                m_LastNotifyBucket = bucket;
                for (ULONG i = 0; i < m_NotifyEventCount; ++i) {
                    if (m_NotifyEvents[i]) {
                        KeSetEvent(m_NotifyEvents[i], 0, FALSE);
                    }
                }
            }
        }
    }

    KeReleaseInStackQueuedSpinLockFromDpcLevel(&lqh);
}

VOID CSonicCoreWaveRTStream::TimerCallback(_In_ PEX_TIMER Timer, _In_opt_ PVOID Context) {
    UNREFERENCED_PARAMETER(Timer);
    CSonicCoreWaveRTStream* stream = (CSonicCoreWaveRTStream*)Context;
    if (stream) {
        stream->OnTimerTick();
    }
}

STDMETHODIMP_(NTSTATUS) CSonicCoreWaveRTStream::SetState(_In_ KSSTATE State) {
    KLOCK_QUEUE_HANDLE lqh;
    KeAcquireInStackQueuedSpinLock(&m_Lock, &lqh);

    KSSTATE prevState = m_State;
    m_State = State;

    if (State == KSSTATE_RUN && prevState != KSSTATE_RUN) {
        m_StartQpc = KeQueryPerformanceCounter(&m_QpcFreq);
        if (prevState == KSSTATE_STOP) {
            m_AccumBytes = 0;
            m_LastTransferPos = 0;
            m_CurrentPos = 0;
            m_LastNotifyBucket = 0;
        } else {
            m_AccumBytes = m_CurrentPos;
            m_LastTransferPos = m_CurrentPos;
        }
        m_Running = TRUE;
        KeReleaseInStackQueuedSpinLock(&lqh);

        BridgeSetStreamState(m_EndpointId, TRUE, m_SampleRate, m_Channels, m_SampleFormat);
        if (m_Timer) {
            ExSetTimer(m_Timer, -20000LL, 2, nullptr); // 2ms low-jitter period
        }
        return STATUS_SUCCESS;
    }

    if (State != KSSTATE_RUN) {
        if (m_Running) {
            m_CurrentPos = ComputeCurrentPositionLocked();
            m_AccumBytes = m_CurrentPos;
            m_Running = FALSE;
        }
        if (State == KSSTATE_STOP) {
            m_AccumBytes = 0;
            m_LastTransferPos = 0;
            m_CurrentPos = 0;
            m_LastNotifyBucket = 0;
            if (m_DmaBuffer && m_BufferSize > 0) {
                RtlZeroMemory(m_DmaBuffer, m_BufferSize);
            }
        }
        KeReleaseInStackQueuedSpinLock(&lqh);

        if (m_Timer) {
            ExCancelTimer(m_Timer, nullptr);
        }
        if (State == KSSTATE_STOP) {
            BridgeSetStreamState(m_EndpointId, FALSE, m_SampleRate, m_Channels, m_SampleFormat);
        }
        return STATUS_SUCCESS;
    }

    KeReleaseInStackQueuedSpinLock(&lqh);
    return STATUS_SUCCESS;
}

STDMETHODIMP_(NTSTATUS) CSonicCoreWaveRTStream::GetPosition(_Out_ PKSAUDIO_POSITION Position) {
    if (!Position) return STATUS_INVALID_PARAMETER;
    KLOCK_QUEUE_HANDLE lqh;
    KeAcquireInStackQueuedSpinLock(&m_Lock, &lqh);
    ULONG pos = ComputeCurrentPositionLocked();
    Position->PlayOffset = pos;
    Position->WriteOffset = pos;
    KeReleaseInStackQueuedSpinLock(&lqh);
    return STATUS_SUCCESS;
}

STDMETHODIMP_(NTSTATUS) CSonicCoreWaveRTStream::AllocateAudioBuffer(
    _In_ ULONG RequestedSize,
    _Out_ PMDL* AudioBufferMdl,
    _Out_ ULONG* ActualSize,
    _Out_ ULONG* OffsetFromFirstPage,
    _Out_ MEMORY_CACHING_TYPE* CacheType
) {
    return AllocateBufferWithNotification(0, RequestedSize, AudioBufferMdl, ActualSize, OffsetFromFirstPage, CacheType);
}

STDMETHODIMP_(VOID) CSonicCoreWaveRTStream::FreeAudioBuffer(
    _In_opt_ PMDL AudioBufferMdl,
    _In_ ULONG BufferSize
) {
    FreeBufferWithNotification(AudioBufferMdl, BufferSize);
}

STDMETHODIMP_(NTSTATUS) CSonicCoreWaveRTStream::AllocateBufferWithNotification(
    _In_ ULONG NotificationCount,
    _In_ ULONG RequestedSize,
    _Out_ PMDL* AudioBufferMdl,
    _Out_ ULONG* ActualSize,
    _Out_ ULONG* OffsetFromFirstPage,
    _Out_ MEMORY_CACHING_TYPE* CacheType
) {
    if (!AudioBufferMdl || !ActualSize || !OffsetFromFirstPage || !CacheType || RequestedSize == 0 || m_BlockAlign == 0) {
        return STATUS_INVALID_PARAMETER;
    }

    ULONG alignedSize = RequestedSize - (RequestedSize % m_BlockAlign);
    if (alignedSize == 0) return STATUS_INVALID_PARAMETER;

    PHYSICAL_ADDRESS highAddr;
    highAddr.QuadPart = 0xFFFFFFFFFFFFFFFFULL;

    PMDL mdl = m_PortStream->AllocatePagesForMdl(highAddr, alignedSize);
    if (!mdl) return STATUS_INSUFFICIENT_RESOURCES;

    uint8_t* mapped = (uint8_t*)m_PortStream->MapAllocatedPages(mdl, MmCached);
    if (!mapped) {
        m_PortStream->FreePagesFromMdl(mdl);
        return STATUS_INSUFFICIENT_RESOURCES;
    }

    RtlZeroMemory(mapped, alignedSize);

    KLOCK_QUEUE_HANDLE lqh;
    KeAcquireInStackQueuedSpinLock(&m_Lock, &lqh);
    m_DmaMdl = mdl;
    m_DmaBuffer = mapped;
    m_BufferSize = alignedSize;
    m_NotificationCount = NotificationCount;
    KeReleaseInStackQueuedSpinLock(&lqh);

    *AudioBufferMdl = mdl;
    *ActualSize = alignedSize;
    *OffsetFromFirstPage = 0;
    *CacheType = MmCached;
    return STATUS_SUCCESS;
}

STDMETHODIMP_(VOID) CSonicCoreWaveRTStream::FreeBufferWithNotification(
    _In_ PMDL AudioBufferMdl,
    _In_ ULONG BufferSize
) {
    UNREFERENCED_PARAMETER(BufferSize);
    KLOCK_QUEUE_HANDLE lqh;
    KeAcquireInStackQueuedSpinLock(&m_Lock, &lqh);
    PMDL mdl = m_DmaMdl;
    uint8_t* buf = m_DmaBuffer;
    if (AudioBufferMdl == mdl) {
        m_DmaMdl = nullptr;
        m_DmaBuffer = nullptr;
        m_BufferSize = 0;
        m_NotificationCount = 0;
    } else {
        mdl = AudioBufferMdl;
        buf = nullptr;
    }
    KeReleaseInStackQueuedSpinLock(&lqh);

    if (buf && mdl && m_PortStream) {
        m_PortStream->UnmapAllocatedPages(buf, mdl);
    }
    if (mdl && m_PortStream) {
        m_PortStream->FreePagesFromMdl(mdl);
    }
}

STDMETHODIMP_(NTSTATUS) CSonicCoreWaveRTStream::RegisterNotificationEvent(_In_ PKEVENT NotificationEvent) {
    if (!NotificationEvent) return STATUS_INVALID_PARAMETER;
    KLOCK_QUEUE_HANDLE lqh;
    KeAcquireInStackQueuedSpinLock(&m_Lock, &lqh);
    for (ULONG i = 0; i < m_NotifyEventCount; ++i) {
        if (m_NotifyEvents[i] == NotificationEvent) {
            KeReleaseInStackQueuedSpinLock(&lqh);
            return STATUS_SUCCESS;
        }
    }
    if (m_NotifyEventCount >= SONICCORE_MAX_NOTIFY_EVENTS) {
        KeReleaseInStackQueuedSpinLock(&lqh);
        return STATUS_INSUFFICIENT_RESOURCES;
    }
    m_NotifyEvents[m_NotifyEventCount++] = NotificationEvent;
    KeReleaseInStackQueuedSpinLock(&lqh);
    return STATUS_SUCCESS;
}

STDMETHODIMP_(NTSTATUS) CSonicCoreWaveRTStream::UnregisterNotificationEvent(_In_ PKEVENT NotificationEvent) {
    if (!NotificationEvent) return STATUS_INVALID_PARAMETER;
    KLOCK_QUEUE_HANDLE lqh;
    KeAcquireInStackQueuedSpinLock(&m_Lock, &lqh);
    for (ULONG i = 0; i < m_NotifyEventCount; ++i) {
        if (m_NotifyEvents[i] == NotificationEvent) {
            for (ULONG j = i + 1; j < m_NotifyEventCount; ++j) {
                m_NotifyEvents[j - 1] = m_NotifyEvents[j];
            }
            m_NotifyEventCount--;
            m_NotifyEvents[m_NotifyEventCount] = nullptr;
            break;
        }
    }
    KeReleaseInStackQueuedSpinLock(&lqh);
    return STATUS_SUCCESS;
}

STDMETHODIMP_(VOID) CSonicCoreWaveRTStream::GetHWLatency(_Out_ KSRTAUDIO_HWLATENCY* hwLatency) {
    if (!hwLatency) return;
    hwLatency->FifoSize = 64;
    hwLatency->ChipsetDelay = 0;
    hwLatency->CodecDelay = 0;
}

STDMETHODIMP_(NTSTATUS) CSonicCoreWaveRTStream::GetPositionRegister(_Out_ KSRTAUDIO_HWREGISTER* Register) {
    UNREFERENCED_PARAMETER(Register);
    return STATUS_NOT_SUPPORTED;
}

STDMETHODIMP_(NTSTATUS) CSonicCoreWaveRTStream::GetClockRegister(_Out_ KSRTAUDIO_HWREGISTER* Register) {
    UNREFERENCED_PARAMETER(Register);
    return STATUS_NOT_SUPPORTED;
}

// ============================================================================
// CSonicCoreWaveRT
// ============================================================================

CSonicCoreWaveRT::CSonicCoreWaveRT(PUNKNOWN pUnknownOuter, SonicCoreEndpointId ep)
    : CUnknown(pUnknownOuter)
    , m_EndpointId(ep)
    , m_Port(nullptr)
{
    RtlZeroMemory(&m_FilterDesc, sizeof(m_FilterDesc));
    RtlZeroMemory(m_Pins, sizeof(m_Pins));
    RtlZeroMemory(m_AudioRanges, sizeof(m_AudioRanges));
    RtlZeroMemory(&m_BridgeRange, sizeof(m_BridgeRange));
    RtlZeroMemory(&m_Node, sizeof(m_Node));

    const ULONG maxCh = (ep == SONICCORE_EP_CHAT || ep == SONICCORE_EP_MIC) ? 2 : 8;
    const BOOLEAN isCapture = (ep == SONICCORE_EP_MIC);

    // Range 0: 32-bit IEEE Float (preferred by audiodg.exe)
    m_AudioRanges[0].DataRange.FormatSize = sizeof(KSDATARANGE_AUDIO);
    m_AudioRanges[0].DataRange.MajorFormat = KSDATAFORMAT_TYPE_AUDIO;
    m_AudioRanges[0].DataRange.SubFormat = KSDATAFORMAT_SUBTYPE_IEEE_FLOAT;
    m_AudioRanges[0].DataRange.Specifier = KSDATAFORMAT_SPECIFIER_WAVEFORMATEX;
    m_AudioRanges[0].MaximumChannels = maxCh;
    m_AudioRanges[0].MinimumBitsPerSample = 32;
    m_AudioRanges[0].MaximumBitsPerSample = 32;
    m_AudioRanges[0].MinimumSampleFrequency = 44100;
    m_AudioRanges[0].MaximumSampleFrequency = 96000;

    // Range 1: 24-bit valid in 32-bit container & 32-bit PCM
    m_AudioRanges[1].DataRange.FormatSize = sizeof(KSDATARANGE_AUDIO);
    m_AudioRanges[1].DataRange.MajorFormat = KSDATAFORMAT_TYPE_AUDIO;
    m_AudioRanges[1].DataRange.SubFormat = KSDATAFORMAT_SUBTYPE_PCM;
    m_AudioRanges[1].DataRange.Specifier = KSDATAFORMAT_SPECIFIER_WAVEFORMATEX;
    m_AudioRanges[1].MaximumChannels = maxCh;
    m_AudioRanges[1].MinimumBitsPerSample = 24;
    m_AudioRanges[1].MaximumBitsPerSample = 32;
    m_AudioRanges[1].MinimumSampleFrequency = 44100;
    m_AudioRanges[1].MaximumSampleFrequency = 96000;

    // Range 2: 16-bit PCM
    m_AudioRanges[2].DataRange.FormatSize = sizeof(KSDATARANGE_AUDIO);
    m_AudioRanges[2].DataRange.MajorFormat = KSDATAFORMAT_TYPE_AUDIO;
    m_AudioRanges[2].DataRange.SubFormat = KSDATAFORMAT_SUBTYPE_PCM;
    m_AudioRanges[2].DataRange.Specifier = KSDATAFORMAT_SPECIFIER_WAVEFORMATEX;
    m_AudioRanges[2].MaximumChannels = maxCh;
    m_AudioRanges[2].MinimumBitsPerSample = 16;
    m_AudioRanges[2].MaximumBitsPerSample = 16;
    m_AudioRanges[2].MinimumSampleFrequency = 44100;
    m_AudioRanges[2].MaximumSampleFrequency = 96000;

    for (int i = 0; i < 3; ++i) {
        m_AudioRangePtrs[i] = (PKSDATARANGE)&m_AudioRanges[i];
    }

    m_BridgeRange.FormatSize = sizeof(KSDATARANGE);
    m_BridgeRange.MajorFormat = KSDATAFORMAT_TYPE_AUDIO;
    m_BridgeRange.SubFormat = KSDATAFORMAT_SUBTYPE_ANALOG;
    m_BridgeRange.Specifier = KSDATAFORMAT_SPECIFIER_NONE;
    m_BridgeRangePtr = &m_BridgeRange;

    // Pin 0: Host Streaming Pin (1 instance mixed by Windows Audio Engine)
    m_Pins[0].MaxGlobalInstanceCount = 1;
    m_Pins[0].MaxFilterInstanceCount = 1;
    m_Pins[0].MinFilterInstanceCount = 1;
    m_Pins[0].AutomationTable = nullptr;
    m_Pins[0].KsPinDescriptor.DataRangesCount = 3;
    m_Pins[0].KsPinDescriptor.DataRanges = m_AudioRangePtrs;
    m_Pins[0].KsPinDescriptor.DataFlow = isCapture ? KSPIN_DATAFLOW_OUT : KSPIN_DATAFLOW_IN;
    m_Pins[0].KsPinDescriptor.Communication = KSPIN_COMMUNICATION_SINK;
    m_Pins[0].KsPinDescriptor.Category = &KSCATEGORY_AUDIO;

    // Pin 1: Bridge Pin (connected to Topology filter)
    m_Pins[1].MaxGlobalInstanceCount = 0;
    m_Pins[1].MaxFilterInstanceCount = 0;
    m_Pins[1].MinFilterInstanceCount = 0;
    m_Pins[1].AutomationTable = nullptr;
    m_Pins[1].KsPinDescriptor.DataRangesCount = 1;
    m_Pins[1].KsPinDescriptor.DataRanges = &m_BridgeRangePtr;
    m_Pins[1].KsPinDescriptor.DataFlow = isCapture ? KSPIN_DATAFLOW_IN : KSPIN_DATAFLOW_OUT;
    m_Pins[1].KsPinDescriptor.Communication = KSPIN_COMMUNICATION_NONE;
    m_Pins[1].KsPinDescriptor.Category = &KSCATEGORY_AUDIO;

    m_Node.Flags = 0;
    m_Node.AutomationTable = nullptr;
    m_Node.Type = isCapture ? &KSNODETYPE_ADC : &KSNODETYPE_DAC;
    m_Node.Name = nullptr;

    if (isCapture) {
        m_Connections[0] = { PCFILTER_NODE, 1, 0, KSNODEPIN_STANDARD_IN };
        m_Connections[1] = { 0, KSNODEPIN_STANDARD_OUT, PCFILTER_NODE, 0 };
    } else {
        m_Connections[0] = { PCFILTER_NODE, 0, 0, KSNODEPIN_STANDARD_IN };
        m_Connections[1] = { 0, KSNODEPIN_STANDARD_OUT, PCFILTER_NODE, 1 };
    }

    m_FilterDesc.Version = 0;
    m_FilterDesc.AutomationTable = nullptr;
    m_FilterDesc.PinSize = sizeof(PCPIN_DESCRIPTOR);
    m_FilterDesc.PinCount = 2;
    m_FilterDesc.Pins = m_Pins;
    m_FilterDesc.NodeSize = sizeof(PCNODE_DESCRIPTOR);
    m_FilterDesc.NodeCount = 1;
    m_FilterDesc.Nodes = &m_Node;
    m_FilterDesc.ConnectionCount = 2;
    m_FilterDesc.Connections = m_Connections;
    m_FilterDesc.CategoryCount = 3;
    m_FilterDesc.Categories = isCapture ? g_WaveCategoriesCapture : g_WaveCategoriesRender;
}

CSonicCoreWaveRT::~CSonicCoreWaveRT() {
    if (m_Port) {
        m_Port->Release();
        m_Port = nullptr;
    }
}

STDMETHODIMP_(NTSTATUS) CSonicCoreWaveRT::NonDelegatingQueryInterface(
    _In_ REFIID Interface,
    _COM_Outptr_ PVOID* Object
) {
    if (!Object) return STATUS_INVALID_PARAMETER;
    if (IsEqualGUIDAligned(Interface, IID_IUnknown)) {
        *Object = PVOID(PUNKNOWN(PMINIPORTWAVERT(this)));
    } else if (IsEqualGUIDAligned(Interface, IID_IMiniport)) {
        *Object = PVOID(PMINIPORT(PMINIPORTWAVERT(this)));
    } else if (IsEqualGUIDAligned(Interface, IID_IMiniportWaveRT)) {
        *Object = PVOID(PMINIPORTWAVERT(this));
    } else {
        *Object = nullptr;
        return STATUS_INVALID_PARAMETER;
    }
    PUNKNOWN(*Object)->AddRef();
    return STATUS_SUCCESS;
}

STDMETHODIMP_(NTSTATUS) CSonicCoreWaveRT::Init(
    _In_ PUNKNOWN UnknownAdapter,
    _In_ PRESOURCELIST ResourceList,
    _In_ PPORTWAVERT Port
) {
    UNREFERENCED_PARAMETER(UnknownAdapter);
    UNREFERENCED_PARAMETER(ResourceList);
    if (!Port) return STATUS_INVALID_PARAMETER;
    m_Port = Port;
    m_Port->AddRef();
    return STATUS_SUCCESS;
}

STDMETHODIMP_(NTSTATUS) CSonicCoreWaveRT::GetDescription(_Out_ PPCFILTER_DESCRIPTOR* Description) {
    if (!Description) return STATUS_INVALID_PARAMETER;
    *Description = &m_FilterDesc;
    return STATUS_SUCCESS;
}

STDMETHODIMP_(NTSTATUS) CSonicCoreWaveRT::DataRangeIntersection(
    _In_ ULONG PinId,
    _In_ PKSDATARANGE DataRange,
    _In_ PKSDATARANGE MatchingDataRange,
    _In_ ULONG OutputBufferLength,
    _Out_writes_bytes_to_opt_(OutputBufferLength, *ResultantFormatLength) PVOID ResultantFormat,
    _Out_ PULONG ResultantFormatLength
) {
    if (PinId != 0 || !DataRange || !MatchingDataRange || !ResultantFormatLength) {
        return STATUS_NOT_IMPLEMENTED;
    }

    if (!IsEqualGUIDAligned(DataRange->MajorFormat, KSDATAFORMAT_TYPE_AUDIO) &&
        !IsEqualGUIDAligned(DataRange->MajorFormat, KSDATAFORMAT_TYPE_WILDCARD)) {
        return STATUS_NO_MATCH;
    }

    if (MatchingDataRange->FormatSize < sizeof(KSDATARANGE_AUDIO)) {
        return STATUS_NO_MATCH;
    }

    PKSDATARANGE_AUDIO mine = (PKSDATARANGE_AUDIO)MatchingDataRange;
    if (!IsEqualGUIDAligned(DataRange->SubFormat, mine->DataRange.SubFormat) &&
        !IsEqualGUIDAligned(DataRange->SubFormat, KSDATAFORMAT_SUBTYPE_WILDCARD)) {
        return STATUS_NO_MATCH;
    }
    if (!IsEqualGUIDAligned(DataRange->Specifier, mine->DataRange.Specifier) &&
        !IsEqualGUIDAligned(DataRange->Specifier, KSDATAFORMAT_SPECIFIER_WILDCARD)) {
        return STATUS_NO_MATCH;
    }

    ULONG maxCh = mine->MaximumChannels;
    ULONG minFreq = mine->MinimumSampleFrequency;
    ULONG maxFreq = mine->MaximumSampleFrequency;
    ULONG minBits = mine->MinimumBitsPerSample;
    ULONG maxBits = mine->MaximumBitsPerSample;

    if (DataRange->FormatSize >= sizeof(KSDATARANGE_AUDIO)) {
        PKSDATARANGE_AUDIO req = (PKSDATARANGE_AUDIO)DataRange;
        if (req->MaximumChannels < maxCh) maxCh = req->MaximumChannels;
        if (req->MinimumSampleFrequency > minFreq) minFreq = req->MinimumSampleFrequency;
        if (req->MaximumSampleFrequency < maxFreq) maxFreq = req->MaximumSampleFrequency;
        if (req->MinimumBitsPerSample > minBits) minBits = req->MinimumBitsPerSample;
        if (req->MaximumBitsPerSample < maxBits) maxBits = req->MaximumBitsPerSample;
    }

    if (maxCh == 0 || minFreq > maxFreq || minBits > maxBits) {
        return STATUS_NO_MATCH;
    }
    if (maxCh != 1 && maxCh != 2 && maxCh != 4 && maxCh != 6 && maxCh != 8) {
        maxCh = (maxCh > 6) ? 6 : 2;
    }

    *ResultantFormatLength = sizeof(KSDATAFORMAT_WAVEFORMATEXTENSIBLE);
    if (OutputBufferLength == 0) {
        return STATUS_BUFFER_OVERFLOW;
    }
    if (OutputBufferLength < sizeof(KSDATAFORMAT_WAVEFORMATEXTENSIBLE) || !ResultantFormat) {
        return STATUS_BUFFER_TOO_SMALL;
    }

    ULONG targetFreq = (m_EndpointId == SONICCORE_EP_CHAT || m_EndpointId == SONICCORE_EP_MIC) ? 48000 : 96000;
    ULONG chosenFreq = (targetFreq >= minFreq && targetFreq <= maxFreq) ? targetFreq : maxFreq;
    ULONG validBits = maxBits;
    ULONG containerBits = (validBits == 24) ? 32 : validBits;

    PKSDATAFORMAT_WAVEFORMATEXTENSIBLE out = (PKSDATAFORMAT_WAVEFORMATEXTENSIBLE)ResultantFormat;
    RtlZeroMemory(out, sizeof(*out));
    out->DataFormat.FormatSize = sizeof(KSDATAFORMAT_WAVEFORMATEXTENSIBLE);
    out->DataFormat.MajorFormat = KSDATAFORMAT_TYPE_AUDIO;
    out->DataFormat.SubFormat = mine->DataRange.SubFormat;
    out->DataFormat.Specifier = KSDATAFORMAT_SPECIFIER_WAVEFORMATEX;
    out->DataFormat.SampleSize = (USHORT)((maxCh * containerBits) / 8);

    out->WaveFormatExt.Format.wFormatTag = WAVE_FORMAT_EXTENSIBLE;
    out->WaveFormatExt.Format.nChannels = (WORD)maxCh;
    out->WaveFormatExt.Format.nSamplesPerSec = chosenFreq;
    out->WaveFormatExt.Format.wBitsPerSample = (WORD)containerBits;
    out->WaveFormatExt.Format.nBlockAlign = (WORD)((maxCh * containerBits) / 8);
    out->WaveFormatExt.Format.nAvgBytesPerSec = chosenFreq * out->WaveFormatExt.Format.nBlockAlign;
    out->WaveFormatExt.Format.cbSize = sizeof(WAVEFORMATEXTENSIBLE) - sizeof(WAVEFORMATEX);
    out->WaveFormatExt.Samples.wValidBitsPerSample = (WORD)validBits;
    out->WaveFormatExt.dwChannelMask = ChannelMaskForCount(maxCh);
    out->WaveFormatExt.SubFormat = mine->DataRange.SubFormat;

    return STATUS_SUCCESS;
}

STDMETHODIMP_(NTSTATUS) CSonicCoreWaveRT::NewStream(
    _Out_ PMINIPORTWAVERTSTREAM* Stream,
    _In_ PPORTWAVERTSTREAM PortStream,
    _In_ ULONG Pin,
    _In_ BOOLEAN Capture,
    _In_ PKSDATAFORMAT DataFormat
) {
    if (!Stream || !PortStream || Pin != 0) {
        return STATUS_INVALID_PARAMETER;
    }
    BOOLEAN expectedCapture = (m_EndpointId == SONICCORE_EP_MIC);
    if (Capture != expectedCapture) {
        return STATUS_INVALID_PARAMETER;
    }

    CSonicCoreWaveRTStream* stream = new (POOL_FLAG_NON_PAGED, SONICCORE_POOL_TAG) CSonicCoreWaveRTStream(nullptr);
    if (!stream) return STATUS_INSUFFICIENT_RESOURCES;
    stream->AddRef();

    NTSTATUS status = stream->Init(this, PortStream, m_EndpointId, Capture, DataFormat);
    if (!NT_SUCCESS(status)) {
        stream->Release();
        return status;
    }

    *Stream = PMINIPORTWAVERTSTREAM(PMINIPORTWAVERTSTREAMNOTIFICATION(stream));
    return STATUS_SUCCESS;
}

STDMETHODIMP_(NTSTATUS) CSonicCoreWaveRT::GetDeviceDescription(_Out_ PDEVICE_DESCRIPTION DeviceDescription) {
    if (!DeviceDescription) return STATUS_INVALID_PARAMETER;
    RtlZeroMemory(DeviceDescription, sizeof(*DeviceDescription));
    DeviceDescription->Version = DEVICE_DESCRIPTION_VERSION;
    DeviceDescription->Master = TRUE;
    DeviceDescription->ScatterGather = TRUE;
    DeviceDescription->Dma32BitAddresses = TRUE;
    DeviceDescription->InterfaceType = Internal;
    DeviceDescription->DmaWidth = Width32Bits;
    DeviceDescription->MaximumLength = 0x100000;
    return STATUS_SUCCESS;
}

NTSTATUS CreateSonicCoreWaveRT(
    _Out_ PUNKNOWN* Unknown,
    _In_ PUNKNOWN UnknownOuter,
    _In_ SonicCoreEndpointId EndpointId
) {
    if (!Unknown) return STATUS_INVALID_PARAMETER;
    CSonicCoreWaveRT* obj = new (POOL_FLAG_NON_PAGED, SONICCORE_POOL_TAG) CSonicCoreWaveRT(UnknownOuter, EndpointId);
    if (!obj) return STATUS_INSUFFICIENT_RESOURCES;
    *Unknown = PUNKNOWN(PMINIPORTWAVERT(obj));
    (*Unknown)->AddRef();
    return STATUS_SUCCESS;
}
