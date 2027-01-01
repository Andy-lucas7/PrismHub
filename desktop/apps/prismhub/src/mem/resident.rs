//! De quem são as páginas que estão na RAM. Só lê, então serve para o app instalado, em uso:
//! `PrismHub.exe --piso residente <pid> [segundos entre leituras] [leituras]`.

use std::collections::HashMap;

use windows::core::Result;
use windows::Win32::Foundation::HANDLE;
use windows::Win32::System::Memory::{VirtualQueryEx, MEMORY_BASIC_INFORMATION, MEM_COMMIT, MEM_IMAGE, MEM_MAPPED, PAGE_WRITECOMBINE};
use windows::Win32::System::ProcessStatus::{GetMappedFileNameW, QueryWorkingSetEx, PSAPI_WORKING_SET_EX_INFORMATION};
use windows::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_INFORMATION, PROCESS_VM_READ};

const PAGE: usize = 4096;

pub fn run(pid: u32, every: u64, times: u32) -> Result<()> {
    // SAFETY: só leitura; o handle vale até o fim do processo.
    let h = unsafe { OpenProcess(PROCESS_QUERY_INFORMATION | PROCESS_VM_READ, false, pid) }?;
    for n in 0..times {
        if n > 0 {
            std::thread::sleep(std::time::Duration::from_secs(every));
        }
        read(h);
    }
    Ok(())
}

fn read(h: HANDLE) {
    // Páginas só dele e divididas com outros programas, por dono.
    let mut by: HashMap<String, (usize, usize)> = HashMap::new();
    let (mut at, mut i) = (0usize, MEMORY_BASIC_INFORMATION::default());
    let mut pages = vec![PSAPI_WORKING_SET_EX_INFORMATION::default(); 4096];
    while unsafe { VirtualQueryEx(h, Some(at as _), &mut i, std::mem::size_of_val(&i)) } != 0 {
        let base = i.BaseAddress as usize;
        if i.State == MEM_COMMIT {
            let (mut own, mut shared) = (0, 0);
            for start in (0..i.RegionSize / PAGE).step_by(pages.len()) {
                let n = pages.len().min(i.RegionSize / PAGE - start);
                for (k, p) in pages[..n].iter_mut().enumerate() {
                    p.VirtualAddress = (base + (start + k) * PAGE) as _;
                }
                if unsafe { QueryWorkingSetEx(h, pages.as_mut_ptr().cast(), (n * std::mem::size_of_val(&pages[0])) as u32) }.is_err() {
                    continue;
                }
                for p in &pages[..n] {
                    // SAFETY: a união é um inteiro; bit 0 = na RAM, bit 15 = divisível com outros.
                    let f = unsafe { p.VirtualAttributes.Flags };
                    if f & 1 != 0 {
                        *(if f & (1 << 15) != 0 { &mut shared } else { &mut own }) += 1;
                    }
                }
            }
            if own + shared > 0 {
                let who = if i.Type == MEM_IMAGE || i.Type == MEM_MAPPED {
                    let mut name = [0u16; 512];
                    let n = unsafe { GetMappedFileNameW(h, i.AllocationBase, &mut name) } as usize;
                    let name = String::from_utf16_lossy(&name[..n]);
                    name.rsplit('\\').next().filter(|s| !s.is_empty()).unwrap_or("(mapeada)").to_lowercase()
                } else if i.Protect.0 & PAGE_WRITECOMBINE.0 != 0 {
                    "(driver)".into()
                } else {
                    format!("(privada {:x}, {} MB)", i.AllocationBase as usize >> 16, i.RegionSize >> 20)
                };
                let e = by.entry(who).or_default();
                e.0 += own;
                e.1 += shared;
            }
        }
        let Some(next) = base.checked_add(i.RegionSize) else { break };
        at = next;
    }
    let mb = |n: usize| (n * PAGE) as f64 / 1_048_576.0;
    let (own, shared) = by.values().fold((0, 0), |a, b| (a.0 + b.0, a.1 + b.1));
    eprintln!("== residente {:.1} MB: {:.1} só dele, {:.1} divididos", mb(own + shared), mb(own), mb(shared));
    let mut by: Vec<_> = by.into_iter().collect();
    by.sort_unstable_by_key(|b| std::cmp::Reverse(b.1 .0 + b.1 .1));
    for (who, (own, shared)) in by.iter().take(45) {
        eprintln!("  {:6.2} + {:6.2}  {who}", mb(*own), mb(*shared));
    }
}
