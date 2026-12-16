#include "Mintopo.h"
#include "SharedBridge.h"

static NTSTATUS GenericBasicSupportMute(PPCPROPERTY_REQUEST PropertyRequest) {
    if (PropertyRequest->ValueSize >= sizeof(KSPROPERTY_DESCRIPTION)) {
        PKSPROPERTY_DESCRIPTION desc = (PKSPROPERTY_DESCRIPTION)PropertyRequest->Value;
        desc->AccessFlags = KSPROPERTY_TYPE_BASICSUPPORT | KSPROPERTY_TYPE_GET | KSPROPERTY_TYPE_SET;
        desc->DescriptionSize = sizeof(KSPROPERTY_DESCRIPTION);
        desc->PropTypeSet.Set = KSPROPTYPESETID_General;
        desc->PropTypeSet.Id = VT_BOOL;
        desc->PropTypeSet.Flags = 0;
        desc->MembersListCount = 0;
        desc->Reserved = 0;
        PropertyRequest->ValueSize = sizeof(KSPROPERTY_DESCRIPTION);
        return STATUS_SUCCESS;
    }
    if (PropertyRequest->ValueSize >= sizeof(ULONG)) {
        *((PULONG)PropertyRequest->Value) = KSPROPERTY_TYPE_BASICSUPPORT | KSPROPERTY_TYPE_GET | KSPROPERTY_TYPE_SET;
        PropertyRequest->ValueSize = sizeof(ULONG);
        return STATUS_SUCCESS;
    }
    PropertyRequest->ValueSize = sizeof(KSPROPERTY_DESCRIPTION);
    return STATUS_BUFFER_TOO_SMALL;
}

static NTSTATUS GenericBasicSupportVolume(PPCPROPERTY_REQUEST PropertyRequest) {
    const ULONG fullSize = sizeof(KSPROPERTY_DESCRIPTION) +
        sizeof(KSPROPERTY_MEMBERSHEADER) +
        sizeof(KSPROPERTY_STEPPING_LONG);

    if (PropertyRequest->ValueSize == 0) {
        PropertyRequest->ValueSize = fullSize;
        return STATUS_BUFFER_OVERFLOW;
    }
    if (PropertyRequest->ValueSize == sizeof(ULONG)) {
        *((PULONG)PropertyRequest->Value) = KSPROPERTY_TYPE_BASICSUPPORT | KSPROPERTY_TYPE_GET | KSPROPERTY_TYPE_SET;
        PropertyRequest->ValueSize = sizeof(ULONG);
        return STATUS_SUCCESS;
    }
    if (PropertyRequest->ValueSize >= sizeof(KSPROPERTY_DESCRIPTION)) {
        PKSPROPERTY_DESCRIPTION desc = (PKSPROPERTY_DESCRIPTION)PropertyRequest->Value;
        desc->AccessFlags = KSPROPERTY_TYPE_BASICSUPPORT | KSPROPERTY_TYPE_GET | KSPROPERTY_TYPE_SET;
        desc->DescriptionSize = fullSize;
        desc->PropTypeSet.Set = KSPROPTYPESETID_General;
        desc->PropTypeSet.Id = VT_I4;
        desc->PropTypeSet.Flags = 0;
        desc->MembersListCount = 1;
        desc->Reserved = 0;

        if (PropertyRequest->ValueSize >= fullSize) {
            PKSPROPERTY_MEMBERSHEADER hdr = (PKSPROPERTY_MEMBERSHEADER)(desc + 1);
            hdr->MembersFlags = KSPROPERTY_MEMBER_STEPPEDRANGES;
            hdr->MembersSize = sizeof(KSPROPERTY_STEPPING_LONG);
            hdr->MembersCount = 1;
            hdr->Flags = 0;

            PKSPROPERTY_STEPPING_LONG step = (PKSPROPERTY_STEPPING_LONG)(hdr + 1);
            step->Bounds.SignedMinimum = -96 * 65536; // -96 dB
            step->Bounds.SignedMaximum = 0;           // 0 dB
            step->SteppingDelta = 32768;              // 0.5 dB
            step->Reserved = 0;
            PropertyRequest->ValueSize = fullSize;
        } else {
            PropertyRequest->ValueSize = sizeof(KSPROPERTY_DESCRIPTION);
        }
        return STATUS_SUCCESS;
    }

    PropertyRequest->ValueSize = fullSize;
    return STATUS_BUFFER_TOO_SMALL;
}

static const PCPROPERTY_ITEM g_VolumeProperties[] = {
    {
        &KSPROPSETID_Audio,
        KSPROPERTY_AUDIO_VOLUMELEVEL,
        PCPROPERTY_ITEM_FLAG_GET | PCPROPERTY_ITEM_FLAG_SET | PCPROPERTY_ITEM_FLAG_BASICSUPPORT,
        CSonicCoreTopology::PropertyHandlerVolume
    },
    {
        &KSPROPSETID_Audio,
        KSPROPERTY_AUDIO_CPU_RESOURCES,
        PCPROPERTY_ITEM_FLAG_GET,
        CSonicCoreTopology::PropertyHandlerCpuResources
    }
};
DEFINE_PCAUTOMATION_TABLE_PROP(g_VolumeAutomation, g_VolumeProperties);

static const PCPROPERTY_ITEM g_MuteProperties[] = {
    {
        &KSPROPSETID_Audio,
        KSPROPERTY_AUDIO_MUTE,
        PCPROPERTY_ITEM_FLAG_GET | PCPROPERTY_ITEM_FLAG_SET | PCPROPERTY_ITEM_FLAG_BASICSUPPORT,
        CSonicCoreTopology::PropertyHandlerMute
    },
    {
        &KSPROPSETID_Audio,
        KSPROPERTY_AUDIO_CPU_RESOURCES,
        PCPROPERTY_ITEM_FLAG_GET,
        CSonicCoreTopology::PropertyHandlerCpuResources
    }
};
DEFINE_PCAUTOMATION_TABLE_PROP(g_MuteAutomation, g_MuteProperties);

static const PCNODE_DESCRIPTOR g_TopoNodes[] = {
    {
        0,
        &g_VolumeAutomation,
        &KSNODETYPE_VOLUME,
        &KSAUDFNAME_WAVE_VOLUME
    },
    {
        0,
        &g_MuteAutomation,
        &KSNODETYPE_MUTE,
        &KSAUDFNAME_WAVE_MUTE
    }
};

static const PCCONNECTION_DESCRIPTOR g_TopoConnections[] = {
    { PCFILTER_NODE, 0, 0, KSNODEPIN_STANDARD_IN },
    { 0, KSNODEPIN_STANDARD_OUT, 1, KSNODEPIN_STANDARD_IN },
    { 1, KSNODEPIN_STANDARD_OUT, PCFILTER_NODE, 1 }
};

static const GUID g_TopoCategories[] = {
    STATIC_KSCATEGORY_AUDIO,
    STATIC_KSCATEGORY_TOPOLOGY
};

static const GUID g_EndpointPinNames[SONICCORE_EP_COUNT] = {
    { 0xa110c001, 0x5a10, 0x4d01, { 0x90, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x01 } }, // SonicCore Game
    { 0xa110c002, 0x5a10, 0x4d01, { 0x90, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x02 } }, // SonicCore Chat
    { 0xa110c003, 0x5a10, 0x4d01, { 0x90, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x03 } }, // SonicCore Media
    { 0xa110c004, 0x5a10, 0x4d01, { 0x90, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x04 } }, // SonicCore Aux
    { 0xa110c005, 0x5a10, 0x4d01, { 0x90, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x05 } }, // SonicCore Mic
};

CSonicCoreTopology::CSonicCoreTopology(PUNKNOWN pUnknownOuter, SonicCoreEndpointId ep)
    : CUnknown(pUnknownOuter)
    , m_EndpointId(ep)
    , m_Port(nullptr)
{
    RtlZeroMemory(&m_FilterDesc, sizeof(m_FilterDesc));
    RtlZeroMemory(m_Pins, sizeof(m_Pins));
    RtlZeroMemory(m_PinDataRanges, sizeof(m_PinDataRanges));

    for (int i = 0; i < 2; ++i) {
        m_PinDataRanges[i].FormatSize = sizeof(KSDATARANGE);
        m_PinDataRanges[i].Flags = 0;
        m_PinDataRanges[i].SampleSize = 0;
        m_PinDataRanges[i].Reserved = 0;
        m_PinDataRanges[i].MajorFormat = KSDATAFORMAT_TYPE_AUDIO;
        m_PinDataRanges[i].SubFormat = KSDATAFORMAT_SUBTYPE_ANALOG;
        m_PinDataRanges[i].Specifier = KSDATAFORMAT_SPECIFIER_NONE;
        m_PinDataRangePtrs[i] = &m_PinDataRanges[i];
    }

    const BOOLEAN isCapture = (ep == SONICCORE_EP_MIC);
    const ULONG epIdx = ((ULONG)ep < SONICCORE_EP_COUNT) ? (ULONG)ep : 0;
    const GUID* renderCat = (ep == SONICCORE_EP_CHAT) ? &KSNODETYPE_HEADSET : &KSNODETYPE_HEADPHONES;

    // Pin 0: Bridge In (Render from WaveRT) or Physical Mic In (Capture)
    m_Pins[0].MaxGlobalInstanceCount = 0;
    m_Pins[0].MaxFilterInstanceCount = 0;
    m_Pins[0].MinFilterInstanceCount = 0;
    m_Pins[0].AutomationTable = nullptr;
    m_Pins[0].KsPinDescriptor.InterfacesCount = 0;
    m_Pins[0].KsPinDescriptor.Interfaces = nullptr;
    m_Pins[0].KsPinDescriptor.MediumsCount = 0;
    m_Pins[0].KsPinDescriptor.Mediums = nullptr;
    m_Pins[0].KsPinDescriptor.DataRangesCount = 1;
    m_Pins[0].KsPinDescriptor.DataRanges = &m_PinDataRangePtrs[0];
    m_Pins[0].KsPinDescriptor.DataFlow = KSPIN_DATAFLOW_IN;
    m_Pins[0].KsPinDescriptor.Communication = KSPIN_COMMUNICATION_NONE;
    m_Pins[0].KsPinDescriptor.Category = isCapture ? &KSNODETYPE_MICROPHONE : &KSCATEGORY_AUDIO;
    m_Pins[0].KsPinDescriptor.Name = isCapture ? &g_EndpointPinNames[epIdx] : nullptr;

    // Pin 1: Physical Output (Render) or Bridge Out (Capture to WaveRT)
    m_Pins[1].MaxGlobalInstanceCount = 0;
    m_Pins[1].MaxFilterInstanceCount = 0;
    m_Pins[1].MinFilterInstanceCount = 0;
    m_Pins[1].AutomationTable = nullptr;
    m_Pins[1].KsPinDescriptor.InterfacesCount = 0;
    m_Pins[1].KsPinDescriptor.Interfaces = nullptr;
    m_Pins[1].KsPinDescriptor.MediumsCount = 0;
    m_Pins[1].KsPinDescriptor.Mediums = nullptr;
    m_Pins[1].KsPinDescriptor.DataRangesCount = 1;
    m_Pins[1].KsPinDescriptor.DataRanges = &m_PinDataRangePtrs[1];
    m_Pins[1].KsPinDescriptor.DataFlow = KSPIN_DATAFLOW_OUT;
    m_Pins[1].KsPinDescriptor.Communication = KSPIN_COMMUNICATION_NONE;
    m_Pins[1].KsPinDescriptor.Category = isCapture ? &KSCATEGORY_AUDIO : renderCat;
    m_Pins[1].KsPinDescriptor.Name = isCapture ? nullptr : &g_EndpointPinNames[epIdx];

    m_FilterDesc.Version = 0;
    m_FilterDesc.AutomationTable = nullptr;
    m_FilterDesc.PinSize = sizeof(PCPIN_DESCRIPTOR);
    m_FilterDesc.PinCount = SIZEOF_ARRAY(m_Pins);
    m_FilterDesc.Pins = m_Pins;
    m_FilterDesc.NodeSize = sizeof(PCNODE_DESCRIPTOR);
    m_FilterDesc.NodeCount = SIZEOF_ARRAY(g_TopoNodes);
    m_FilterDesc.Nodes = g_TopoNodes;
    m_FilterDesc.ConnectionCount = SIZEOF_ARRAY(g_TopoConnections);
    m_FilterDesc.Connections = g_TopoConnections;
    m_FilterDesc.CategoryCount = SIZEOF_ARRAY(g_TopoCategories);
    m_FilterDesc.Categories = g_TopoCategories;
}

CSonicCoreTopology::~CSonicCoreTopology() {
    if (m_Port) {
        m_Port->Release();
        m_Port = nullptr;
    }
}

STDMETHODIMP_(NTSTATUS) CSonicCoreTopology::NonDelegatingQueryInterface(
    _In_ REFIID Interface,
    _COM_Outptr_ PVOID* Object
) {
    if (!Object) return STATUS_INVALID_PARAMETER;
    if (IsEqualGUIDAligned(Interface, IID_IUnknown)) {
        *Object = PVOID(PUNKNOWN(PMINIPORTTOPOLOGY(this)));
    } else if (IsEqualGUIDAligned(Interface, IID_IMiniport)) {
        *Object = PVOID(PMINIPORT(PMINIPORTTOPOLOGY(this)));
    } else if (IsEqualGUIDAligned(Interface, IID_IMiniportTopology)) {
        *Object = PVOID(PMINIPORTTOPOLOGY(this));
    } else {
        *Object = nullptr;
        return STATUS_INVALID_PARAMETER;
    }
    PUNKNOWN(*Object)->AddRef();
    return STATUS_SUCCESS;
}

STDMETHODIMP_(NTSTATUS) CSonicCoreTopology::Init(
    _In_ PUNKNOWN UnknownAdapter,
    _In_ PRESOURCELIST ResourceList,
    _In_ PPORTTOPOLOGY Port
) {
    UNREFERENCED_PARAMETER(UnknownAdapter);
    UNREFERENCED_PARAMETER(ResourceList);
    if (!Port) return STATUS_INVALID_PARAMETER;
    m_Port = Port;
    m_Port->AddRef();
    return STATUS_SUCCESS;
}

STDMETHODIMP_(NTSTATUS) CSonicCoreTopology::GetDescription(
    _Out_ PPCFILTER_DESCRIPTOR* Description
) {
    if (!Description) return STATUS_INVALID_PARAMETER;
    *Description = &m_FilterDesc;
    return STATUS_SUCCESS;
}

STDMETHODIMP_(NTSTATUS) CSonicCoreTopology::DataRangeIntersection(
    _In_ ULONG PinId,
    _In_ PKSDATARANGE DataRange,
    _In_ PKSDATARANGE MatchingDataRange,
    _In_ ULONG OutputBufferLength,
    _Out_writes_bytes_to_opt_(OutputBufferLength, *ResultantFormatLength) PVOID ResultantFormat,
    _Out_ PULONG ResultantFormatLength
) {
    UNREFERENCED_PARAMETER(PinId);
    UNREFERENCED_PARAMETER(DataRange);
    UNREFERENCED_PARAMETER(MatchingDataRange);
    UNREFERENCED_PARAMETER(OutputBufferLength);
    UNREFERENCED_PARAMETER(ResultantFormat);
    UNREFERENCED_PARAMETER(ResultantFormatLength);
    return STATUS_NOT_IMPLEMENTED;
}

NTSTATUS CSonicCoreTopology::PropertyHandlerVolume(PPCPROPERTY_REQUEST PropertyRequest) {
    CSonicCoreTopology* self = (CSonicCoreTopology*)PMINIPORTTOPOLOGY(PropertyRequest->MajorTarget);
    if (!self) return STATUS_INVALID_PARAMETER;

    if (PropertyRequest->Verb & KSPROPERTY_TYPE_BASICSUPPORT) {
        return GenericBasicSupportVolume(PropertyRequest);
    }

    if (PropertyRequest->ValueSize < sizeof(LONG)) {
        PropertyRequest->ValueSize = sizeof(LONG);
        return STATUS_BUFFER_TOO_SMALL;
    }

    if (PropertyRequest->Verb & KSPROPERTY_TYPE_GET) {
        *((PLONG)PropertyRequest->Value) = BridgeGetTopologyVolume(self->m_EndpointId);
        PropertyRequest->ValueSize = sizeof(LONG);
        return STATUS_SUCCESS;
    }

    if (PropertyRequest->Verb & KSPROPERTY_TYPE_SET) {
        LONG vol = *((PLONG)PropertyRequest->Value);
        if (vol > 0) vol = 0;
        if (vol < -96 * 65536) vol = -96 * 65536;
        BridgeSetTopologyVolume(self->m_EndpointId, vol);
        return STATUS_SUCCESS;
    }

    return STATUS_INVALID_PARAMETER;
}

NTSTATUS CSonicCoreTopology::PropertyHandlerMute(PPCPROPERTY_REQUEST PropertyRequest) {
    CSonicCoreTopology* self = (CSonicCoreTopology*)PMINIPORTTOPOLOGY(PropertyRequest->MajorTarget);
    if (!self) return STATUS_INVALID_PARAMETER;

    if (PropertyRequest->Verb & KSPROPERTY_TYPE_BASICSUPPORT) {
        return GenericBasicSupportMute(PropertyRequest);
    }

    if (PropertyRequest->ValueSize < sizeof(BOOL)) {
        PropertyRequest->ValueSize = sizeof(BOOL);
        return STATUS_BUFFER_TOO_SMALL;
    }

    if (PropertyRequest->Verb & KSPROPERTY_TYPE_GET) {
        *((PBOOL)PropertyRequest->Value) = BridgeGetTopologyMute(self->m_EndpointId);
        PropertyRequest->ValueSize = sizeof(BOOL);
        return STATUS_SUCCESS;
    }

    if (PropertyRequest->Verb & KSPROPERTY_TYPE_SET) {
        BOOL muted = *((PBOOL)PropertyRequest->Value);
        BridgeSetTopologyMute(self->m_EndpointId, muted != FALSE);
        return STATUS_SUCCESS;
    }

    return STATUS_INVALID_PARAMETER;
}

NTSTATUS CSonicCoreTopology::PropertyHandlerCpuResources(PPCPROPERTY_REQUEST PropertyRequest) {
    if (PropertyRequest->ValueSize < sizeof(ULONG)) {
        PropertyRequest->ValueSize = sizeof(ULONG);
        return STATUS_BUFFER_TOO_SMALL;
    }
    if (PropertyRequest->Verb & KSPROPERTY_TYPE_GET) {
        *((PULONG)PropertyRequest->Value) = KSAUDIO_CPU_RESOURCES_NOT_HOST_CPU;
        PropertyRequest->ValueSize = sizeof(ULONG);
        return STATUS_SUCCESS;
    }
    return STATUS_INVALID_PARAMETER;
}

NTSTATUS CreateSonicCoreTopology(
    _Out_ PUNKNOWN* Unknown,
    _In_ PUNKNOWN UnknownOuter,
    _In_ SonicCoreEndpointId EndpointId
) {
    if (!Unknown) return STATUS_INVALID_PARAMETER;
    CSonicCoreTopology* obj = new (POOL_FLAG_NON_PAGED, SONICCORE_POOL_TAG) CSonicCoreTopology(UnknownOuter, EndpointId);
    if (!obj) return STATUS_INSUFFICIENT_RESOURCES;
    *Unknown = PUNKNOWN(PMINIPORTTOPOLOGY(obj));
    (*Unknown)->AddRef();
    return STATUS_SUCCESS;
}
