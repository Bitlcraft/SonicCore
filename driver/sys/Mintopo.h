#pragma once

#include "DriverCommon.h"

class CSonicCoreTopology : public IMiniportTopology, public CUnknown {
private:
    SonicCoreEndpointId m_EndpointId;
    PPORTTOPOLOGY       m_Port;
    PCFILTER_DESCRIPTOR m_FilterDesc;
    PCPIN_DESCRIPTOR    m_Pins[2];
    KSDATARANGE         m_PinDataRanges[2];
    PKSDATARANGE        m_PinDataRangePtrs[2];

public:
    DECLARE_STD_UNKNOWN();
    CSonicCoreTopology(PUNKNOWN pUnknownOuter, SonicCoreEndpointId ep);
    virtual ~CSonicCoreTopology();

    IMP_IMiniportTopology;

    static NTSTATUS PropertyHandlerVolume(PPCPROPERTY_REQUEST PropertyRequest);
    static NTSTATUS PropertyHandlerMute(PPCPROPERTY_REQUEST PropertyRequest);
    static NTSTATUS PropertyHandlerCpuResources(PPCPROPERTY_REQUEST PropertyRequest);
};

NTSTATUS CreateSonicCoreTopology(
    _Out_ PUNKNOWN* Unknown,
    _In_  PUNKNOWN UnknownOuter,
    _In_  SonicCoreEndpointId EndpointId
);
