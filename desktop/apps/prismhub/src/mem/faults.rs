//! Quem traz páginas de volta para a RAM: esvazia a de uma cópia de teste e anota cada falta de página, com a
//! thread, o código que tocou e o que foi tocado. `PrismHub.exe --piso faltas <pid> [segundos]`.

use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

use windows::core::{Result, HSTRING};
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, Thread32First, Thread32Next, TH32CS_SNAPTHREAD, THREADENTRY32};
use windows::Win32::System::ProcessStatus::{EmptyWorkingSet, GetMappedFileNameW, GetWsChangesEx, InitializeProcessForWsWatch, PSAPI_WS_WATCH_INFORMATION_EX};
use windows::Win32::System::Memory::{VirtualQueryEx, MEMORY_BASIC_INFORMATION, MEM_PRIVATE};
use windows::Win32::System::Threading::{GetThreadDescription, OpenProcess, OpenThread, PROCESS_QUERY_INFORMATION, PROCESS_SET_INFORMATION, PROCESS_SET_QUOTA, PROCESS_VM_READ, THREAD_QUERY_LIMITED_INFORMATION};

/// Módulo e deslocamento de um endereço.
fn place(h: HANDLE, at: usize) -> (String, usize) {
    let mut i = MEMORY_BASIC_INFORMATION::default();
    // SAFETY: saída local do tamanho informado.
    if unsafe { VirtualQueryEx(h, Some(at as _), &mut i, std::mem::size_of_val(&i)) } == 0 {
        return ("(kernel)".into(), 0);
    }
    if i.Type == MEM_PRIVATE {
        return ("(privada)".into(), 0);
    }
    let mut name = [0u16; 512];
    let n = unsafe { GetMappedFileNameW(h, i.AllocationBase, &mut name) } as usize;
    let name = String::from_utf16_lossy(&name[..n]);
    (name.rsplit('\\').next().unwrap_or_default().to_lowercase(), at - i.AllocationBase as usize)
}

/// Threads vivas do processo, com o nome que têm.
fn threads(pid: u32, names: &mut HashMap<u32, String>) -> HashSet<u32> {
    let mut alive = HashSet::new();
    let Ok(s) = (unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0) }) else { return alive };
    let mut t = THREADENTRY32 { dwSize: std::mem::size_of::<THREADENTRY32>() as u32, ..Default::default() };
    let mut more = unsafe { Thread32First(s, &mut t) }.is_ok();
    while more {
        if t.th32OwnerProcessID == pid {
            alive.insert(t.th32ThreadID);
            names.entry(t.th32ThreadID).or_insert_with(|| unsafe {
                let Ok(h) = OpenThread(THREAD_QUERY_LIMITED_INFORMATION, false, t.th32ThreadID) else { return "?".into() };
                let name = GetThreadDescription(h).map(|p| HSTRING::from_wide(p.as_wide()).unwrap_or_default().to_string()).unwrap_or_default();
                let _ = CloseHandle(h);
                if name.is_empty() { format!("sem nome {}", t.th32ThreadID) } else { name }
            });
        }
        more = unsafe { Thread32Next(s, &mut t) }.is_ok();
    }
    let _ = unsafe { CloseHandle(s) };
    alive
}

pub fn run(pid: u32, secs: u32) -> Result<()> {
    // SAFETY: o processo é uma cópia de teste nossa; as saídas são locais.
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_INFORMATION | PROCESS_VM_READ | PROCESS_SET_INFORMATION | PROCESS_SET_QUOTA, false, pid)?;
        InitializeProcessForWsWatch(h)?;
        EmptyWorkingSet(h)?;
        let start = Instant::now();
        let mut names = HashMap::new();
        let first = threads(pid, &mut names);
        let mut seen = first.clone();
        let mut buf = vec![PSAPI_WS_WATCH_INFORMATION_EX::default(); 65536];
        // (thread, código, tocado) -> faltas, primeiro e último segundo.
        let mut by: HashMap<(String, String, String), (u32, f32, f32)> = HashMap::new();
        let mut per_sec: Vec<u32> = vec![0; secs as usize + 2];
        while start.elapsed() < Duration::from_secs(secs.into()) {
            std::thread::sleep(Duration::from_millis(100));
            let now = start.elapsed().as_secs_f32();
            for t in threads(pid, &mut names) {
                if seen.insert(t) {
                    eprintln!("  {now:.1} s: thread nova {}", names[&t]);
                }
            }
            let mut size = std::mem::size_of_val(&buf[..]) as u32;
            if GetWsChangesEx(h, buf.as_mut_ptr(), &mut size).is_err() {
                continue;
            }
            for f in buf.iter().take_while(|f| !f.BasicInfo.FaultingPc.is_null()) {
                per_sec[now as usize] += 1;
                let (code, off) = place(h, f.BasicInfo.FaultingPc as usize);
                let code = if code.ends_with(".exe") { format!("{code}+{:x}", off & !0xfff) } else { code };
                let who = names.get(&(f.FaultingThreadId as u32)).cloned().unwrap_or_else(|| "(já saiu)".into());
                let e = by.entry((who, code, place(h, f.BasicInfo.FaultingVa as usize).0)).or_insert((0, now, now));
                e.0 += 1;
                e.2 = now;
            }
        }
        eprintln!("== faltas por segundo: {per_sec:?}");
        let mut who: HashMap<&str, u32> = HashMap::new();
        for ((t, ..), n) in &by {
            *who.entry(t).or_default() += n.0;
        }
        let mut who: Vec<_> = who.into_iter().collect();
        who.sort_unstable_by_key(|w| std::cmp::Reverse(w.1));
        eprintln!("== por thread: {who:?}");
        let mut by: Vec<_> = by.iter().collect();
        by.sort_unstable_by_key(|b| std::cmp::Reverse(b.1 .0));
        for ((t, code, what), (n, a, b)) in by.iter().take(60) {
            eprintln!("  {n:5} [{a:.1}-{b:.1} s] {t}: {code} -> {what}");
        }
        CloseHandle(h)
    }
}
