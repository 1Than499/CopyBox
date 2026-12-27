use std::mem::{size_of, zeroed};

use windows::Win32::Foundation::{BOOL, HANDLE};
use windows::Win32::System::ProcessStatus::{EmptyWorkingSet, PROCESS_MEMORY_COUNTERS_EX};
use windows::Win32::System::Threading::GetCurrentProcess;

#[repr(C)]
struct ProcessMemoryCountersEx2 {
    cb: u32,
    page_fault_count: u32,
    peak_working_set_size: usize,
    working_set_size: usize,
    quota_peak_paged_pool_usage: usize,
    quota_paged_pool_usage: usize,
    quota_peak_non_paged_pool_usage: usize,
    quota_non_paged_pool_usage: usize,
    pagefile_usage: usize,
    peak_pagefile_usage: usize,
    private_usage: usize,
    private_working_set_size: usize,
    shared_commit_usage: u64,
}

#[repr(C)]
struct VmCountersEx2 {
    peak_virtual_size: usize,
    virtual_size: usize,
    page_fault_count: u32,
    peak_working_set_size: usize,
    working_set_size: usize,
    quota_peak_paged_pool_usage: usize,
    quota_paged_pool_usage: usize,
    quota_peak_non_paged_pool_usage: usize,
    quota_non_paged_pool_usage: usize,
    pagefile_usage: usize,
    peak_pagefile_usage: usize,
    private_usage: usize,
    private_working_set_size: usize,
    shared_commit_usage: u64,
}

#[link(name = "psapi")]
extern "system" {
    fn GetProcessMemoryInfo(
        hprocess: HANDLE,
        ppsmemcounters: *mut ProcessMemoryCountersEx2,
        cb: u32,
    ) -> BOOL;
}

#[link(name = "ntdll")]
extern "system" {
    fn NtQueryInformationProcess(
        process_handle: HANDLE,
        process_information_class: i32,
        process_information: *mut VmCountersEx2,
        process_information_length: i32,
        return_length: *mut i32,
    ) -> i32;
}

/// Zero-allocation Private Working Set matching Windows Task Manager "Memory" column.
pub fn get_private_working_set_bytes() -> u64 {
    unsafe {
        let hproc = GetCurrentProcess();
        let mut pmc: ProcessMemoryCountersEx2 = zeroed();
        let cb = size_of::<ProcessMemoryCountersEx2>() as u32;
        pmc.cb = cb;
        if GetProcessMemoryInfo(hproc, &mut pmc, cb).as_bool() && pmc.private_working_set_size > 0 {
            return pmc.private_working_set_size as u64;
        }

        let mut vm: VmCountersEx2 = zeroed();
        let mut ret_len = 0i32;
        if NtQueryInformationProcess(
            hproc,
            3, // ProcessVmCounters
            &mut vm,
            size_of::<VmCountersEx2>() as i32,
            &mut ret_len,
        ) == 0
            && vm.private_working_set_size > 0
        {
            return vm.private_working_set_size as u64;
        }

        // Legacy Win10 (e.g. LTSC 2019 / 17763) fallback: retry with exact PROCESS_MEMORY_COUNTERS_EX
        // struct size (44 bytes on 32-bit x86, 72 bytes on 64-bit x64) so memory never reads 0.0 MB.
        let legacy_cb = size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
        let mut legacy_pmc: ProcessMemoryCountersEx2 = zeroed();
        legacy_pmc.cb = legacy_cb;
        if GetProcessMemoryInfo(hproc, &mut legacy_pmc, legacy_cb).as_bool() {
            if legacy_pmc.private_usage > 0 {
                return legacy_pmc.private_usage as u64;
            }
            if legacy_pmc.working_set_size > 0 {
                return legacy_pmc.working_set_size as u64;
            }
        }

        pmc.working_set_size as u64
    }
}

pub fn get_formatted_memory_usage() -> String {
    let mb = get_private_working_set_bytes() as f64 / (1024.0 * 1024.0);
    format!("{mb:.1} MB")
}

pub fn trim_working_set() {
    unsafe {
        let _ = EmptyWorkingSet(GetCurrentProcess());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_counter_struct_sizes_match_win32_abi_on_both_x86_and_x64() {
        let ex_sz = size_of::<PROCESS_MEMORY_COUNTERS_EX>();
        let ex2_sz = size_of::<ProcessMemoryCountersEx2>();
        #[cfg(target_pointer_width = "32")]
        {
            assert_eq!(ex_sz, 44);
            assert_eq!(ex2_sz, 56);
        }
        #[cfg(target_pointer_width = "64")]
        {
            assert_eq!(ex_sz, 80);
            assert_eq!(ex2_sz, 96);
        }
    }
}
