#pragma once

#ifdef _KERNEL_MODE
#include <ntddk.h>
typedef unsigned char uint8_t;
typedef short int16_t;
typedef unsigned short uint16_t;
typedef unsigned int uint32_t;
typedef unsigned long long uint64_t;
typedef int int32_t;
#else
#include <stdint.h>
#include <winioctl.h>
#endif

#define SONICCORE_ABI_VERSION 1

// Device and Symbolic Link names
#define SONICCORE_NT_DEVICE_NAME L"\\Device\\SonicCoreVad"
#define SONICCORE_DOS_DEVICE_NAME L"\\DosDevices\\SonicCoreVad"
#define SONICCORE_USER_DEVICE_PATH "\\\\.\\SonicCoreVad"

// Virtual channel indices
enum SonicCoreEndpointId {
    SONICCORE_EP_GAME  = 0, // Render: up to 8ch (7.1), 48/96 kHz
    SONICCORE_EP_CHAT  = 1, // Render: 2ch, 48/96 kHz
    SONICCORE_EP_MEDIA = 2, // Render: 2ch/7.1, 48/96 kHz
    SONICCORE_EP_AUX   = 3, // Render: 2ch/7.1, 48/96 kHz
    SONICCORE_EP_MIC   = 4, // Capture: 1ch/2ch, 48/96 kHz
    SONICCORE_EP_COUNT = 5
};

enum SonicCoreSampleFormat {
    SONICCORE_FMT_NONE       = 0,
    SONICCORE_FMT_PCM16      = 1,
    SONICCORE_FMT_PCM24_IN32 = 2,
    SONICCORE_FMT_PCM32      = 3,
    SONICCORE_FMT_FLOAT32    = 4
};

#define SONICCORE_MAX_CHANNELS 8
#define SONICCORE_EXCHANGE_MAX_FRAMES 1024

// IOCTL codes (Method Buffered = 0, File Any Access = 0)
#ifndef CTL_CODE
#define CTL_CODE(DeviceType, Function, Method, Access) \
    (((DeviceType) << 16) | ((Access) << 14) | ((Function) << 2) | (Method))
#endif
#ifndef FILE_DEVICE_UNKNOWN
#define FILE_DEVICE_UNKNOWN 0x00000022
#endif
#ifndef METHOD_BUFFERED
#define METHOD_BUFFERED 0
#endif
#ifndef FILE_ANY_ACCESS
#define FILE_ANY_ACCESS 0
#endif

#define IOCTL_SONICCORE_GET_STATUS \
    CTL_CODE(FILE_DEVICE_UNKNOWN, 0x800, METHOD_BUFFERED, FILE_ANY_ACCESS)

#define IOCTL_SONICCORE_EXCHANGE_AUDIO \
    CTL_CODE(FILE_DEVICE_UNKNOWN, 0x801, METHOD_BUFFERED, FILE_ANY_ACCESS)

#pragma pack(push, 1)

typedef struct _SONICCORE_ENDPOINT_STATUS {
    uint32_t active;          // 1 if KS stream is in KSSTATE_RUN
    uint32_t sample_rate;     // e.g. 48000 or 96000
    uint16_t channels;        // 1, 2, 6, 8
    uint16_t sample_format;   // SonicCoreSampleFormat
    uint32_t ring_fill_frames;
    uint32_t ring_capacity_frames;
    uint64_t total_frames;
    uint32_t xruns;           // overruns/underruns
    int32_t  topo_volume_db_q16; // 16.16 fixed-point dB from Windows topology
    uint32_t topo_muted;      // 1 if muted in Windows Sound
} SONICCORE_ENDPOINT_STATUS;

typedef struct _SONICCORE_STATUS_RESPONSE {
    uint32_t abi_version;
    uint32_t driver_ready;
    SONICCORE_ENDPOINT_STATUS endpoints[SONICCORE_EP_COUNT];
} SONICCORE_STATUS_RESPONSE;

// Packed exchange request: sends processed Mic capture frames IN, receives 4 Playback channels OUT
typedef struct _SONICCORE_EXCHANGE_REQUEST {
    uint32_t abi_version;
    uint32_t mic_frames;          // Number of frames in mic_data (0..SONICCORE_EXCHANGE_MAX_FRAMES)
    uint32_t mic_channels;        // 1 or 2
    uint32_t mic_sample_rate;     // Expected 48000 or 96000
    uint32_t mic_sample_format;   // SonicCoreSampleFormat (usually PCM32 or FLOAT32)
    uint32_t max_read_frames[4];  // Max frames to read from Game, Chat, Media, Aux
    uint32_t mic_data[SONICCORE_EXCHANGE_MAX_FRAMES * 2];
} SONICCORE_EXCHANGE_REQUEST;

typedef struct _SONICCORE_EXCHANGE_RESPONSE {
    uint32_t abi_version;
    SONICCORE_ENDPOINT_STATUS endpoints[SONICCORE_EP_COUNT];
    uint32_t read_frames[4];      // Frames returned for Game, Chat, Media, Aux
    // Raw channel-interleaved samples (each sample stored as uint32_t matching endpoint sample_format)
    uint32_t game_data[SONICCORE_EXCHANGE_MAX_FRAMES * 8];
    uint32_t chat_data[SONICCORE_EXCHANGE_MAX_FRAMES * 2];
    uint32_t media_data[SONICCORE_EXCHANGE_MAX_FRAMES * 8];
    uint32_t aux_data[SONICCORE_EXCHANGE_MAX_FRAMES * 8];
} SONICCORE_EXCHANGE_RESPONSE;

#pragma pack(pop)
