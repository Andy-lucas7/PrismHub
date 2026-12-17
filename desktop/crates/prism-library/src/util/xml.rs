//! XML achatado: lista de elementos (nome local + atributos + texto). Suficiente para manifestos.

use quick_xml::events::Event;
use quick_xml::Reader;

#[derive(Debug, Clone, Default)]
pub struct El {
    pub name: String,
    pub attrs: Vec<(String, String)>,
    pub text: String,
    /// Caminho de nomes dos ancestrais ("Package/Applications/Application").
    pub path: String,
}

impl El {
    pub fn attr(&self, k: &str) -> Option<&str> {
        self.attrs.iter().find(|(a, _)| a.eq_ignore_ascii_case(k)).map(|(_, v)| v.as_str())
    }
}

pub fn parse(src: &str) -> Vec<El> {
    let mut r = Reader::from_str(src);
    let mut out: Vec<El> = Vec::new();
    let mut stack: Vec<(String, usize)> = Vec::new();
    loop {
        match r.read_event() {
            Ok(ev @ (Event::Start(_) | Event::Empty(_))) => {
                let (e, empty) = match ev {
                    Event::Start(e) => (e, false),
                    Event::Empty(e) => (e, true),
                    _ => unreachable!(),
                };
                let name = String::from_utf8_lossy(e.local_name().as_ref()).into_owned();
                let attrs = e
                    .attributes()
                    .filter_map(|a| a.ok())
                    .map(|a| {
                        (
                            String::from_utf8_lossy(a.key.local_name().as_ref()).into_owned(),
                            a.unescape_value().map(|v| v.into_owned()).unwrap_or_default(),
                        )
                    })
                    .collect();
                let path = stack.iter().map(|(n, _)| n.as_str()).chain(std::iter::once(name.as_str())).collect::<Vec<_>>().join("/");
                out.push(El { name: name.clone(), attrs, text: String::new(), path });
                if !empty {
                    stack.push((name, out.len() - 1));
                }
            }
            Ok(Event::End(_)) => {
                stack.pop();
            }
            Ok(Event::Text(t)) => {
                if let Some((_, i)) = stack.last() {
                    if let Ok(s) = t.unescape() {
                        out[*i].text.push_str(s.trim());
                    }
                }
            }
            Ok(Event::CData(t)) => {
                if let Some((_, i)) = stack.last() {
                    out[*i].text.push_str(&String::from_utf8_lossy(&t));
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }
    out
}
