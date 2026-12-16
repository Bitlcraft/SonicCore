#pragma once

#include "DriverCommon.h"

#define SONICCORE_MAX_NOTIFY_EVENTS 8

class CSonicCoreWaveRT;

class CSonicCoreWaveRTStream
    : public IMiniportWaveRTStreamNotification
    , public CUnknown
{
private:
    CSonicCoreWaveRT* m_Miniport;
    PPORTWAVERTSTREAM m_PortStream;
    SonicCoreEndpointId m_EndpointId;
    BOOLEAN m_Capture;

    KSPIN_LOCK m_Lock;
    PEX_TIMER m_Timer;
    BOOLEAN m_Running;

    PMDL m_DmaMdl;
    uint8_t* m_DmaBuffer;
    ULONG m_BufferSize;
    ULONG m_NotificationCount;

    uint32_t m_SampleRate;
    uint16_t m_Channels;
    uint16_t m_BitsPerSample;
    uint16_t m_ValidBits;
    uint16_t m_BytesPerSample;
    uint16_t m_SampleFormat;
    ULONG m_BlockAlign;
    ULONG m_ByteRate;

    LARGE_INTEGER m_StartQpc;
    LARGE_INTEGER m_QpcFreq;
    ULONG m_AccumBytes;
    ULONG m_LastTransferPos;
    ULONG m_CurrentPos;
    ULONG m_LastNotifyBucket;
    KSSTATE m_State;

    PKEVENT m_NotifyEvents[SONICCORE_MAX_NOTIFY_EVENTS];
    ULONG m_NotifyEventCount;

    static EXT_CALLBACK TimerCallback;
    VOID OnTimerTick();
    ULONG ComputeCurrentPositionLocked();

public:
    DECLARE_STD_UNKNOWN();
    CSonicCoreWaveRTStream(PUNKNOWN pUnknownOuter);
    virtual ~CSonicCoreWaveRTStream();

    NTSTATUS Init(
        _In_ CSonicCoreWaveRT* Miniport,
        _In_ PPORTWAVERTSTREAM PortStream,
        _In_ SonicCoreEndpointId EndpointId,
        _In_ BOOLEAN Capture,
        _In_ PKSDATAFORMAT DataFormat
    );

    IMP_IMiniportWaveRTStream;
    IMP_IMiniportWaveRTStreamNotification;
};

class CSonicCoreWaveRT
    : public IMiniportWaveRT
    , public CUnknown
{
private:
    SonicCoreEndpointId m_EndpointId;
    PPORTWAVERT m_Port;
    PCFILTER_DESCRIPTOR m_FilterDesc;
    PCPIN_DESCRIPTOR m_Pins[2];
    KSDATARANGE_AUDIO m_AudioRanges[3];
    PKSDATARANGE m_AudioRangePtrs[3];
    KSDATARANGE m_BridgeRange;
    PKSDATARANGE m_BridgeRangePtr;
    PCNODE_DESCRIPTOR m_Node;
    PCCONNECTION_DESCRIPTOR m_Connections[2];

public:
    DECLARE_STD_UNKNOWN();
    CSonicCoreWaveRT(PUNKNOWN pUnknownOuter, SonicCoreEndpointId ep);
    virtual ~CSonicCoreWaveRT();

    IMP_IMiniportWaveRT;

    SonicCoreEndpointId EndpointId() const { return m_EndpointId; }
};

NTSTATUS CreateSonicCoreWaveRT(
    _Out_ PUNKNOWN* Unknown,
    _In_  PUNKNOWN UnknownOuter,
    _In_  SonicCoreEndpointId EndpointId
);
