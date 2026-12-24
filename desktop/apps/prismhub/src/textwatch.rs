//! Descobre quando um campo de texto de outro programa ganha o foco, pela automação de interface do
//! Windows. Só pergunta enquanto alguém está no controle (ou transmitindo): parado, a thread dorme.

use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use windows::core::Interface;
use windows::Win32::Foundation::RECT;
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED};
use windows::Win32::UI::Accessibility::{
    CUIAutomation8, IUIAutomation2, IUIAutomationElement, IUIAutomationValuePattern, UIA_ComboBoxControlTypeId, UIA_DocumentControlTypeId,
    UIA_EditControlTypeId, UIA_ValuePatternId,
};

const EVERY: Duration = Duration::from_millis(180);

/// Campo de texto em foco. `id` muda quando o foco vai para outro.
#[derive(Clone, Copy, PartialEq)]
pub struct Field {
    pub id: u32,
    pub rect: RECT,
}

pub struct TextWatch {
    armed: Arc<AtomicBool>,
    field: Arc<Mutex<Option<Field>>>,
    thread: std::thread::Thread,
}

impl TextWatch {
    pub fn start() -> Option<Self> {
        let armed = Arc::new(AtomicBool::new(false));
        let field = Arc::new(Mutex::new(None));
        let (a, f) = (armed.clone(), field.clone());
        let t = std::thread::Builder::new().name("campo-de-texto".into()).spawn(move || watch(&a, &f)).ok()?;
        Some(Self { armed, field, thread: t.thread().clone() })
    }

    /// Liga ou desliga a procura.
    pub fn arm(&self, on: bool) {
        if self.armed.swap(on, Relaxed) != on {
            if on {
                self.thread.unpark();
            } else {
                *self.field.lock().unwrap() = None;
            }
        }
    }

    pub fn field(&self) -> Option<Field> {
        *self.field.lock().unwrap()
    }
}

fn watch(armed: &AtomicBool, out: &Mutex<Option<Field>>) {
    let mut ui: Option<IUIAutomation2> = None;
    let mut last: Option<IUIAutomationElement> = None;
    let mut id = 0u32;
    loop {
        if !armed.load(Relaxed) {
            last = None;
            std::thread::park();
            continue;
        }
        let ui = match &ui {
            Some(u) => u,
            None => {
                // A automação só é carregada no primeiro uso do controle fora do hub.
                let made: windows::core::Result<IUIAutomation2> = unsafe {
                    let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
                    CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER)
                };
                match made {
                    Ok(u) => {
                        // Programa travado não pode segurar a procura.
                        unsafe {
                            let _ = u.SetConnectionTimeout(400);
                            let _ = u.SetTransactionTimeout(400);
                        }
                        ui.insert(u)
                    }
                    Err(e) => {
                        eprintln!("[prismhub] automação de interface: {e}");
                        return;
                    }
                }
            }
        };
        let found = unsafe { ui.GetFocusedElement() }.ok().filter(|e| editable(e));
        let field = found.as_ref().map(|e| unsafe {
            let same = last.as_ref().is_some_and(|l| ui.CompareElements(l, e).is_ok_and(|b| b.as_bool()));
            if !same {
                id += 1;
            }
            Field { id, rect: e.CurrentBoundingRectangle().unwrap_or_default() }
        });
        last = found;
        if armed.load(Relaxed) {
            *out.lock().unwrap() = field;
        }
        std::thread::sleep(EVERY);
    }
}

/// Aceita digitação: campo, lista editável ou documento que não seja só de leitura.
fn editable(e: &IUIAutomationElement) -> bool {
    unsafe {
        let Ok(kind) = e.CurrentControlType() else { return false };
        if ![UIA_EditControlTypeId, UIA_DocumentControlTypeId, UIA_ComboBoxControlTypeId].contains(&kind) {
            return false;
        }
        if !e.CurrentIsEnabled().is_ok_and(|b| b.as_bool()) {
            return false;
        }
        let value = e.GetCurrentPattern(UIA_ValuePatternId).ok().and_then(|p| p.cast::<IUIAutomationValuePattern>().ok());
        match value {
            Some(v) => v.CurrentIsReadOnly().is_ok_and(|r| !r.as_bool()),
            // Campo simples sem o padrão de valor ainda é um campo; documento e lista, não.
            None => kind == UIA_EditControlTypeId,
        }
    }
}
