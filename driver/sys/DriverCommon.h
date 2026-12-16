#pragma once

#define _NEW_DELETE_OPERATORS_

#include <portcls.h>
#include <stdunk.h>
#include <wdmsec.h>
#include "../common/SonicCoreIoctl.h"

// Non-inline kernel operator new with POOL_FLAGS (stdunk.lib provides unsized operator delete)
void* __cdecl operator new(size_t size, POOL_FLAGS flags, ULONG tag);
void* __cdecl operator new[](size_t size, POOL_FLAGS flags, ULONG tag);
void __cdecl operator delete(void* ptr, size_t size) noexcept;
void __cdecl operator delete[](void* ptr, size_t size) noexcept;

#define SONICCORE_POOL_TAG 'rcnS'

// Helper converting old POOL_TYPE macros when STD_CREATE_BODY_* is used or custom alloc
inline NTSTATUS SonicCoreAllocResult(void* p) {
    return p ? STATUS_SUCCESS : STATUS_INSUFFICIENT_RESOURCES;
}
