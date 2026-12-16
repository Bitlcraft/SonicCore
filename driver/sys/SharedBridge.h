#pragma once

#include "DriverCommon.h"

#define SONICCORE_RING_CAPACITY_FRAMES 16384

struct EndpointBridge {
    KSPIN_LOCK lock;
    uint32_t* ring;              // NonPagedPoolNx: capacity_frames * max_channels
    uint32_t max_channels;       // 8 for Game/Media/Aux, 2 for Chat/Mic
    uint32_t read_frame;
    uint32_t write_frame;
    uint32_t fill_frames;

    uint32_t active;
    uint32_t sample_rate;
    uint16_t channels;
    uint16_t stream_format;      // WaveRT stream format reported to user-mode
    uint16_t ring_format;        // Actual sample format stored inside ring[]
    uint64_t total_frames;
    uint32_t xruns;

    int32_t topo_volume_db_q16;  // 16.16 fixed point dB (0 = 0 dB)
    uint32_t topo_muted;
};

NTSTATUS BridgeInitialize();
VOID BridgeShutdown();

VOID BridgeSetStreamState(
    SonicCoreEndpointId ep,
    BOOLEAN active,
    uint32_t sample_rate,
    uint16_t channels,
    uint16_t sample_format
);

VOID BridgeSetTopologyVolume(SonicCoreEndpointId ep, LONG volume_db_q16);
LONG BridgeGetTopologyVolume(SonicCoreEndpointId ep);
VOID BridgeSetTopologyMute(SonicCoreEndpointId ep, BOOL muted);
BOOL BridgeGetTopologyMute(SonicCoreEndpointId ep);

// Called by WaveRT Render timer (<= DISPATCH_LEVEL): pushes raw audio frames from DMA buffer into ring.
// Zero FPU instructions! Converts 16-bit PCM to 32-bit PCM word if needed, or copies 32-bit/float32 raw bits.
VOID BridgePushRenderBytes(
    SonicCoreEndpointId ep,
    const uint8_t* src,
    ULONG byte_count,
    uint16_t channels,
    uint16_t bytes_per_sample,
    uint16_t sample_format
);

// Called by WaveRT Capture timer (<= DISPATCH_LEVEL): pops processed mic frames from ring into DMA buffer.
// Fills silence on underrun.
VOID BridgePopCaptureBytes(
    SonicCoreEndpointId ep,
    uint8_t* dst,
    ULONG byte_count,
    uint16_t channels,
    uint16_t bytes_per_sample,
    uint16_t sample_format
);

NTSTATUS BridgeHandleDeviceControl(PIRP Irp);
