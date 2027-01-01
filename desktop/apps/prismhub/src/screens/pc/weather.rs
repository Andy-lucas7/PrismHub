//! Clima do widget: a cidade que a pessoa escolheu, pelo Open-Meteo (sem chave e sem localizar o
//! PC). Cada pedido é uma thread curta, e só há pedido com o widget à vista.

use std::sync::mpsc;
use std::time::{Duration, Instant};

use prism_library::art::http;
use serde::{Deserialize, Serialize};
use serde_json::Value;

const FRESH: Duration = Duration::from_secs(15 * 60);
const RETRY: Duration = Duration::from_secs(2 * 60);
const FOUND_MAX: usize = 6;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct City {
    pub name: String,
    /// Estado e país, para não confundir cidades de mesmo nome.
    pub region: String,
    pub lat: f64,
    pub lon: f64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Day {
    /// 0 = domingo.
    pub weekday: u8,
    pub code: u8,
    pub max: i32,
    pub min: i32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Forecast {
    pub temp: i32,
    pub feels: i32,
    pub code: u8,
    pub day: bool,
    /// Hoje e os três dias seguintes.
    pub days: Vec<Day>,
}

#[derive(Default)]
pub struct Weather {
    pub now: Option<Forecast>,
    /// O último pedido da previsão não teve resposta.
    pub failed: bool,
    /// De que cidade é o pedido mais recente, e quando foi feito.
    asked: Option<(City, Instant)>,
    rx: Option<mpsc::Receiver<Option<Forecast>>>,
    /// Resposta da busca de cidade; `None` dentro = a busca falhou.
    pub found: Option<Option<Vec<City>>>,
    search_rx: Option<mpsc::Receiver<Option<Vec<City>>>>,
}

fn spawn<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> mpsc::Receiver<T> {
    let (tx, rx) = mpsc::channel();
    let _ = std::thread::Builder::new().name("prismhub-clima".into()).spawn(move || {
        let _ = tx.send(f());
    });
    rx
}

impl Weather {
    /// Chamado com o widget à vista: pede a previsão quando a que há envelheceu. Devolve quando
    /// olhar de novo.
    pub fn want(&mut self, city: &City) -> Instant {
        let other = self.asked.as_ref().is_none_or(|(c, _)| c != city);
        if other {
            self.now = None;
            self.failed = false;
        }
        let wait = if self.failed { RETRY } else { FRESH };
        if other || (self.rx.is_none() && self.asked.as_ref().is_some_and(|(_, at)| at.elapsed() >= wait)) {
            let url = forecast_url(city);
            self.rx = Some(spawn(move || parse_forecast(&http::get_json(&url, None)?)));
            self.asked = Some((city.clone(), Instant::now()));
        }
        let now = Instant::now();
        if self.rx.is_some() {
            return now + Duration::from_millis(200);
        }
        self.asked.as_ref().map_or(now, |(_, at)| *at + wait)
    }

    pub fn search(&mut self, query: &str) {
        let url = format!("https://geocoding-api.open-meteo.com/v1/search?name={}&count={FOUND_MAX}&language=pt&format=json", http::enc(query));
        self.found = None;
        self.search_rx = Some(spawn(move || parse_cities(&http::get_json(&url, None)?)));
    }

    pub fn searching(&self) -> bool {
        self.search_rx.is_some()
    }

    pub fn clear_search(&mut self) {
        self.found = None;
        self.search_rx = None;
    }

    /// `true` = chegou resposta.
    pub fn poll(&mut self) -> bool {
        let mut any = false;
        if let Some(r) = self.rx.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.rx = None;
            self.failed = r.is_none();
            // Sem resposta, a previsão anterior continua na tela.
            if r.is_some() {
                self.now = r;
            }
            any = true;
        }
        if let Some(r) = self.search_rx.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.search_rx = None;
            self.found = Some(r);
            any = true;
        }
        any
    }
}

fn forecast_url(c: &City) -> String {
    format!(
        "https://api.open-meteo.com/v1/forecast?latitude={:.4}&longitude={:.4}&current=temperature_2m,apparent_temperature,weather_code,is_day&daily=weather_code,temperature_2m_max,temperature_2m_min&timezone=auto&forecast_days=4",
        c.lat, c.lon
    )
}

fn parse_forecast(v: &Value) -> Option<Forecast> {
    let cur = &v["current"];
    let round = |v: &Value| v.as_f64().map(|t| t.round() as i32);
    let daily = &v["daily"];
    let days = daily["time"]
        .as_array()?
        .iter()
        .enumerate()
        .filter_map(|(i, t)| {
            Some(Day {
                weekday: weekday(t.as_str()?)?,
                code: u8::try_from(daily["weather_code"][i].as_u64()?).ok()?,
                max: round(&daily["temperature_2m_max"][i])?,
                min: round(&daily["temperature_2m_min"][i])?,
            })
        })
        .collect();
    Some(Forecast {
        temp: round(&cur["temperature_2m"])?,
        feels: round(&cur["apparent_temperature"])?,
        code: u8::try_from(cur["weather_code"].as_u64()?).ok()?,
        day: cur["is_day"].as_u64() != Some(0),
        days,
    })
}

fn parse_cities(v: &Value) -> Option<Vec<City>> {
    // Sem nenhum resultado a resposta vem sem a lista.
    let Some(list) = v["results"].as_array() else { return v.is_object().then(Vec::new) };
    Some(
        list.iter()
            .filter_map(|c| {
                let region = [c["admin1"].as_str(), c["country"].as_str()].into_iter().flatten().collect::<Vec<_>>().join(", ");
                Some(City { name: c["name"].as_str()?.into(), region, lat: c["latitude"].as_f64()?, lon: c["longitude"].as_f64()? })
            })
            .take(FOUND_MAX)
            .collect(),
    )
}

/// Dia da semana (0 = domingo) de uma data `AAAA-MM-DD` (método de Sakamoto).
fn weekday(date: &str) -> Option<u8> {
    let mut it = date.split('-').map(|n| n.parse::<i32>().ok());
    let (mut y, m, d) = (it.next()??, it.next()??, it.next()??);
    const T: [i32; 12] = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    let t = *T.get(usize::try_from(m - 1).ok()?)?;
    if m < 3 {
        y -= 1;
    }
    Some((y + y / 4 - y / 100 + y / 400 + t + d).rem_euclid(7) as u8)
}

/// O código de tempo da OMM em palavras e no símbolo da fonte de ícones do Windows.
pub fn describe(code: u8, day: bool) -> (&'static str, char) {
    let clear = if day { '\u{E706}' } else { '\u{E708}' };
    match code {
        0 => ("Céu limpo", clear),
        1 => ("Quase limpo", clear),
        2 => ("Parcialmente nublado", '\u{E753}'),
        3 => ("Nublado", '\u{E753}'),
        45 | 48 => ("Neblina", '\u{E753}'),
        51..=57 => ("Garoa", '\u{EB42}'),
        61..=67 => ("Chuva", '\u{EB42}'),
        71..=77 | 85 | 86 => ("Neve", '\u{E9CA}'),
        80..=82 => ("Pancadas de chuva", '\u{EB42}'),
        95..=99 => ("Tempestade", '\u{E945}'),
        _ => ("Tempo", '\u{E753}'),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn le_a_previsao() {
        let v = json!({
            "current": {"temperature_2m": 27.6, "apparent_temperature": 30.2, "weather_code": 80, "is_day": 0},
            "daily": {"time": ["2027-01-01", "2027-01-02"], "weather_code": [80, 3],
                      "temperature_2m_max": [31.4, 29.5], "temperature_2m_min": [21.2, 20.6]}
        });
        let f = parse_forecast(&v).unwrap();
        assert_eq!((f.temp, f.feels, f.code, f.day), (28, 30, 80, false));
        // 1º de janeiro de 2027 é uma sexta.
        assert_eq!(f.days, [Day { weekday: 5, code: 80, max: 31, min: 21 }, Day { weekday: 6, code: 3, max: 30, min: 21 }]);
        assert!(parse_forecast(&json!({"error": true})).is_none());
    }

    #[test]
    fn le_as_cidades() {
        let v = json!({"results": [{"name": "Recife", "admin1": "Pernambuco", "country": "Brasil", "latitude": -8.05, "longitude": -34.9}]});
        let c = parse_cities(&v).unwrap();
        assert_eq!((c[0].name.as_str(), c[0].region.as_str()), ("Recife", "Pernambuco, Brasil"));
        assert_eq!(parse_cities(&json!({"generationtime_ms": 0.1})), Some(Vec::new()));
    }
}
