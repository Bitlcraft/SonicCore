#include <initguid.h>
#include "DriverCommon.h"
#include "SharedBridge.h"
#include "Mintopo.h"
#include "Minwavert.h"

// Custom control device class GUID: {9E1B5D4A-4A5E-4F92-8B1F-5C7E90A1B201}
DEFINE_GUID(GUID_SONICCORE_CONTROL_CLASS,
    0x9e1b5d4a, 0x4a5e, 0x4f92, 0x8b, 0x1f, 0x5c, 0x7e, 0x90, 0xa1, 0xb2, 0x01);

static PDEVICE_OBJECT g_ControlDevice = nullptr;
static PDRIVER_UNLOAD g_PcDriverUnload = nullptr;

struct EndpointNames {
    SonicCoreEndpointId id;
    PWSTR wave_name;
    PWSTR topo_name;
};

static EndpointNames g_EndpointsConfig[SONICCORE_EP_COUNT] = {
    { SONICCORE_EP_GAME,  const_cast<PWSTR>(L"WaveGame"),  const_cast<PWSTR>(L"TopoGame")  },
    { SONICCORE_EP_CHAT,  const_cast<PWSTR>(L"WaveChat"),  const_cast<PWSTR>(L"TopoChat")  },
    { SONICCORE_EP_MEDIA, const_cast<PWSTR>(L"WaveMedia"), const_cast<PWSTR>(L"TopoMedia") },
    { SONICCORE_EP_AUX,   const_cast<PWSTR>(L"WaveAux"),   const_cast<PWSTR>(L"TopoAux")   },
    { SONICCORE_EP_MIC,   const_cast<PWSTR>(L"WaveMic"),   const_cast<PWSTR>(L"TopoMic")   },
};

static NTSTATUS RegisterEndpointPair(
    _In_ PDEVICE_OBJECT DeviceObject,
    _In_ PIRP Irp,
    _In_ PRESOURCELIST ResourceList,
    _In_ const EndpointNames* cfg
) {
    NTSTATUS status;
    PPORT topoPort = nullptr;
    PUNKNOWN topoMini = nullptr;
    PPORT wavePort = nullptr;
    PUNKNOWN waveMini = nullptr;

    status = PcNewPort(&topoPort, CLSID_PortTopology);
    if (!NT_SUCCESS(status)) goto Cleanup;

    status = CreateSonicCoreTopology(&topoMini, nullptr, cfg->id);
    if (!NT_SUCCESS(status)) goto Cleanup;

    status = topoPort->Init(DeviceObject, Irp, topoMini, nullptr, ResourceList);
    if (!NT_SUCCESS(status)) goto Cleanup;

    status = PcRegisterSubdevice(DeviceObject, cfg->topo_name, topoPort);
    if (!NT_SUCCESS(status)) goto Cleanup;

    status = PcNewPort(&wavePort, CLSID_PortWaveRT);
    if (!NT_SUCCESS(status)) goto Cleanup;

    status = CreateSonicCoreWaveRT(&waveMini, nullptr, cfg->id);
    if (!NT_SUCCESS(status)) goto Cleanup;

    status = wavePort->Init(DeviceObject, Irp, waveMini, nullptr, ResourceList);
    if (!NT_SUCCESS(status)) goto Cleanup;

    status = PcRegisterSubdevice(DeviceObject, cfg->wave_name, wavePort);
    if (!NT_SUCCESS(status)) goto Cleanup;

    if (cfg->id == SONICCORE_EP_MIC) {
        status = PcRegisterPhysicalConnection(DeviceObject, topoPort, 1, wavePort, 1);
    } else {
        status = PcRegisterPhysicalConnection(DeviceObject, wavePort, 1, topoPort, 0);
    }

Cleanup:
    if (waveMini) waveMini->Release();
    if (wavePort) wavePort->Release();
    if (topoMini) topoMini->Release();
    if (topoPort) topoPort->Release();
    return status;
}

static NTSTATUS StartDevice(
    _In_ PDEVICE_OBJECT DeviceObject,
    _In_ PIRP Irp,
    _In_ PRESOURCELIST ResourceList
) {
    UNREFERENCED_PARAMETER(ResourceList);

    PRESOURCELIST emptyList = nullptr;
    NTSTATUS status = PcNewResourceList(&emptyList, nullptr, PagedPool, nullptr, 0);
    if (!NT_SUCCESS(status)) {
        return status;
    }

    for (int i = 0; i < SONICCORE_EP_COUNT; ++i) {
        status = RegisterEndpointPair(DeviceObject, Irp, emptyList, &g_EndpointsConfig[i]);
        if (!NT_SUCCESS(status)) {
            break;
        }
    }

    if (emptyList) {
        emptyList->Release();
    }
    return status;
}

static NTSTATUS AddDevice(
    _In_ PDRIVER_OBJECT DriverObject,
    _In_ PDEVICE_OBJECT PhysicalDeviceObject
) {
    return PcAddAdapterDevice(
        DriverObject,
        PhysicalDeviceObject,
        StartDevice,
        16,
        0
    );
}

static NTSTATUS DispatchCreateCloseCleanup(
    _In_ PDEVICE_OBJECT DeviceObject,
    _In_ PIRP Irp
) {
    if (DeviceObject == g_ControlDevice) {
        Irp->IoStatus.Status = STATUS_SUCCESS;
        Irp->IoStatus.Information = 0;
        IoCompleteRequest(Irp, IO_NO_INCREMENT);
        return STATUS_SUCCESS;
    }
    return PcDispatchIrp(DeviceObject, Irp);
}

static NTSTATUS DispatchDeviceControl(
    _In_ PDEVICE_OBJECT DeviceObject,
    _In_ PIRP Irp
) {
    if (DeviceObject == g_ControlDevice) {
        NTSTATUS status = BridgeHandleDeviceControl(Irp);
        Irp->IoStatus.Status = status;
        IoCompleteRequest(Irp, IO_NO_INCREMENT);
        return status;
    }
    return PcDispatchIrp(DeviceObject, Irp);
}

static VOID DriverUnload(_In_ PDRIVER_OBJECT DriverObject) {
    if (g_ControlDevice) {
        UNICODE_STRING dosName;
        RtlInitUnicodeString(&dosName, SONICCORE_DOS_DEVICE_NAME);
        IoDeleteSymbolicLink(&dosName);
        IoDeleteDevice(g_ControlDevice);
        g_ControlDevice = nullptr;
    }

    BridgeShutdown();

    if (g_PcDriverUnload) {
        g_PcDriverUnload(DriverObject);
    }
}

extern "C" NTSTATUS DriverEntry(
    _In_ PDRIVER_OBJECT DriverObject,
    _In_ PUNICODE_STRING RegistryPathName
) {
    NTSTATUS status = BridgeInitialize();
    if (!NT_SUCCESS(status)) {
        return status;
    }

    status = PcInitializeAdapterDriver(DriverObject, RegistryPathName, AddDevice);
    if (!NT_SUCCESS(status)) {
        BridgeShutdown();
        return status;
    }

    g_PcDriverUnload = DriverObject->DriverUnload;
    DriverObject->DriverUnload = DriverUnload;

    DriverObject->MajorFunction[IRP_MJ_CREATE] = DispatchCreateCloseCleanup;
    DriverObject->MajorFunction[IRP_MJ_CLOSE] = DispatchCreateCloseCleanup;
    DriverObject->MajorFunction[IRP_MJ_CLEANUP] = DispatchCreateCloseCleanup;
    DriverObject->MajorFunction[IRP_MJ_DEVICE_CONTROL] = DispatchDeviceControl;

    UNICODE_STRING ntName;
    UNICODE_STRING dosName;
    UNICODE_STRING sddl;
    RtlInitUnicodeString(&ntName, SONICCORE_NT_DEVICE_NAME);
    RtlInitUnicodeString(&dosName, SONICCORE_DOS_DEVICE_NAME);
    // Allow System, Builtin Admins, and Interactive Users (for dev --console runs)
    RtlInitUnicodeString(&sddl, L"D:P(A;;GA;;;SY)(A;;GA;;;BA)(A;;GRGW;;;IU)");

    status = IoCreateDeviceSecure(
        DriverObject,
        0,
        &ntName,
        FILE_DEVICE_UNKNOWN,
        FILE_DEVICE_SECURE_OPEN,
        FALSE,
        &sddl,
        &GUID_SONICCORE_CONTROL_CLASS,
        &g_ControlDevice
    );
    if (!NT_SUCCESS(status)) {
        DriverUnload(DriverObject);
        return status;
    }

    g_ControlDevice->Flags |= DO_BUFFERED_IO;
    g_ControlDevice->Flags &= ~DO_DEVICE_INITIALIZING;

    status = IoCreateSymbolicLink(&dosName, &ntName);
    if (!NT_SUCCESS(status)) {
        DriverUnload(DriverObject);
        return status;
    }

    return STATUS_SUCCESS;
}
