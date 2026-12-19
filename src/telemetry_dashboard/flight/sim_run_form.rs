//! The Simulator's run form: what to run (the station's engines and motor
//! models), the inputs, the radio loss and cut, the presets. The station
//! validates again and refuses a run on a real-hardware station; the form
//! shows the station's reason on its disabled Run button.
use serde_json::{Value, json};

/// The form's fields as typed (text), turned into a request by [`build`].
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Form {
    pub name: String,
    pub preset: String,
    pub kind: String,
    pub motor_model: String,
    pub csv: String,
    /// "fill" (fill_kg) or "target" (target_apogee_m: the planner's solver fills for it).
    pub fill_by: String,
    pub fill_kg: String,
    pub target_apogee_m: String,
    pub supercharge_psi: String,
    pub tank_temp_c: String,
    pub set_wind: bool,
    pub wind_mps: String,
    pub wind_from_deg: String,
    pub gust_mps: String,
    pub tilt_deg: String,
    pub azimuth_deg: String,
    pub radio_loss_pct: String,
    pub cut: bool,
    pub cut_s: String,
    pub samples: String,
}

fn text(v: &Value, digits: usize) -> String {
    v.as_f64()
        .filter(|x| x.is_finite())
        .map(|x| {
            let t = format!("{x:.digits$}");
            if t.contains('.') {
                t.trim_end_matches('0').trim_end_matches('.').to_string()
            } else {
                t
            }
        })
        .unwrap_or_default()
}

impl Form {
    /// The station's defaults (`catalog.defaults`), its default motor model.
    pub(crate) fn from_catalog(catalog: &Value) -> Self {
        let d = &catalog["defaults"];
        let motor = catalog["motor_models"]
            .as_array()
            .and_then(|m| {
                m.iter()
                    .find(|x| x["default"] == true)
                    .or_else(|| m.first())
            })
            .and_then(|m| m["id"].as_str())
            .unwrap_or("")
            .to_string();
        Self {
            kind: d["kind"].as_str().unwrap_or("flight").to_string(),
            motor_model: motor,
            fill_by: "target".into(),
            target_apogee_m: text(&d["target_apogee_m"], 0),
            supercharge_psi: text(&d["supercharge_psi"], 0),
            tank_temp_c: text(&d["tank_temp_c"], 1),
            set_wind: false,
            wind_mps: text(&d["wind"]["speed_mps"], 1),
            wind_from_deg: text(&d["wind"]["from_deg"], 0),
            gust_mps: text(&d["wind"]["gust_mps"], 1),
            tilt_deg: text(&d["launch"]["tilt_deg"], 1),
            azimuth_deg: text(&d["launch"]["azimuth_deg"], 0),
            radio_loss_pct: text(&d["radio_loss_pct"], 0),
            samples: text(&d["dispersion_samples"], 0),
            ..Self::default()
        }
        .with_planning_fill(d)
        .normalized()
    }

    /// The station's planning targets (Simulator › Targets), when set, start
    /// each run at their fill instead of a target apogee.
    fn with_planning_fill(mut self, defaults: &Value) -> Self {
        if defaults["fill_kg"]
            .as_f64()
            .is_some_and(|f| f.is_finite() && f > 0.0)
        {
            self.fill_by = "fill".into();
            self.fill_kg = text(&defaults["fill_kg"], 2);
        }
        self
    }

    fn normalized(mut self) -> Self {
        if self.radio_loss_pct.is_empty() {
            self.radio_loss_pct = "0".into();
        }
        self
    }

    /// A preset's request over the station's defaults.
    pub(crate) fn with_preset(catalog: &Value, preset: &Value) -> Self {
        let mut f = Self::from_catalog(catalog);
        let r = &preset["request"];
        f.preset = preset["name"].as_str().unwrap_or("").to_string();
        if let Some(k) = r["kind"].as_str() {
            f.kind = k.into();
        }
        if let Some(m) = r["motor_model"].as_str() {
            f.motor_model = m.into();
        }
        if let Some(c) = r["thrust_curve_csv"].as_str() {
            f.csv = c.into();
        }
        if r["fill_kg"].is_number() {
            f.fill_by = "fill".into();
            f.fill_kg = text(&r["fill_kg"], 2);
        }
        if r["target_apogee_m"].is_number() {
            f.fill_by = "target".into();
            f.target_apogee_m = text(&r["target_apogee_m"], 0);
        }
        for (key, field, digits) in [
            ("supercharge_psi", &mut f.supercharge_psi, 0),
            ("tank_temp_c", &mut f.tank_temp_c, 1),
            ("radio_loss_pct", &mut f.radio_loss_pct, 0),
            ("dispersion_samples", &mut f.samples, 0),
        ] {
            if r[key].is_number() {
                *field = text(&r[key], digits);
            }
        }
        if r["wind"].is_object() {
            f.set_wind = true;
            f.wind_mps = text(&r["wind"]["speed_mps"], 1);
            f.wind_from_deg = text(&r["wind"]["from_deg"], 0);
            if r["wind"]["gust_mps"].is_number() {
                f.gust_mps = text(&r["wind"]["gust_mps"], 1);
            }
        }
        if r["launch"].is_object() {
            f.tilt_deg = text(&r["launch"]["tilt_deg"], 1);
            f.azimuth_deg = text(&r["launch"]["azimuth_deg"], 0);
        }
        if r["radio_cut_s"].is_number() {
            f.cut = true;
            f.cut_s = text(&r["radio_cut_s"], 1);
        }
        f
    }
}

fn number(label: &str, value: &str, lo: f64, hi: f64) -> Result<Option<f64>, String> {
    let t = value.trim();
    if t.is_empty() {
        return Ok(None);
    }
    let v: f64 = t
        .parse()
        .map_err(|_| format!("{label}: “{t}” is not a number."))?;
    if !v.is_finite() || v < lo || v > hi {
        return Err(format!("{label} must be {lo}–{hi}."));
    }
    Ok(Some(v))
}

/// The request the form describes (`POST /api/sim/runs`), within the
/// station's `limits`; an empty field is the station's default.
pub(crate) fn build(f: &Form, catalog: &Value) -> Result<Value, String> {
    let lim = |k: &str| {
        let l = &catalog["limits"][k];
        (
            l[0].as_f64().unwrap_or(f64::MIN),
            l[1].as_f64().unwrap_or(f64::MAX),
        )
    };
    let mut r = serde_json::Map::new();
    let name = f.name.trim();
    if name.chars().count() > 80 {
        return Err("The name is limited to 80 characters.".into());
    }
    if !name.is_empty() {
        r.insert("name".into(), json!(name));
    }
    r.insert(
        "kind".into(),
        json!(if f.kind.is_empty() {
            "flight"
        } else {
            f.kind.as_str()
        }),
    );
    if !f.motor_model.is_empty() {
        r.insert("motor_model".into(), json!(f.motor_model));
        let needs = catalog["motor_models"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|m| m["id"] == f.motor_model.as_str() && m["needs_curve"] == true);
        if needs {
            if f.csv.trim().is_empty() {
                return Err(
                    "This motor model flies a thrust curve: paste or choose a CSV (t_s,thrust_n)."
                        .into(),
                );
            }
            r.insert("thrust_curve_csv".into(), json!(f.csv));
        }
    }
    let put = |r: &mut serde_json::Map<String, Value>,
               key: &str,
               label: &str,
               value: &str|
     -> Result<(), String> {
        let (lo, hi) = lim(key);
        if let Some(v) = number(label, value, lo, hi)? {
            r.insert(key.into(), json!(v));
        }
        Ok(())
    };
    if f.fill_by == "fill" {
        put(&mut r, "fill_kg", "Fill", &f.fill_kg)?;
        if !r.contains_key("fill_kg") {
            return Err("Enter the fill mass, or choose a target apogee.".into());
        }
    } else {
        put(
            &mut r,
            "target_apogee_m",
            "Target apogee",
            &f.target_apogee_m,
        )?;
    }
    put(&mut r, "supercharge_psi", "Supercharge", &f.supercharge_psi)?;
    put(&mut r, "tank_temp_c", "Tank temperature", &f.tank_temp_c)?;
    if f.set_wind {
        let (lo, hi) = lim("wind_mps");
        let speed = number("Wind", &f.wind_mps, lo, hi)?.ok_or("Enter the wind speed.")?;
        let from = number("Wind direction", &f.wind_from_deg, 0.0, 360.0)?
            .ok_or("Enter where the wind blows from.")?;
        let mut w = json!({"speed_mps": speed, "from_deg": from});
        if let Some(g) = number("Gust", &f.gust_mps, lo, hi)? {
            w["gust_mps"] = json!(g);
        }
        r.insert("wind".into(), w);
    }
    if f.kind != "ground_test" {
        let (lo, hi) = lim("tilt_deg");
        let tilt = number("Rail tilt", &f.tilt_deg, lo, hi)?;
        let az = number("Rail azimuth", &f.azimuth_deg, 0.0, 360.0)?;
        if tilt.is_some() || az.is_some() {
            let mut l = json!({});
            if let Some(t) = tilt {
                l["tilt_deg"] = json!(t);
            }
            if let Some(a) = az {
                l["azimuth_deg"] = json!(a);
            }
            r.insert("launch".into(), l);
        }
        put(
            &mut r,
            "dispersion_samples",
            "Dispersion samples",
            &f.samples,
        )?;
        if let Some(n) = r.get("dispersion_samples").and_then(Value::as_f64) {
            r.insert("dispersion_samples".into(), json!(n.round() as u64));
        }
    }
    put(&mut r, "radio_loss_pct", "Radio loss", &f.radio_loss_pct)?;
    if f.cut {
        let (lo, hi) = lim("radio_cut_s");
        let cut = number("Radio cut", &f.cut_s, lo, hi)?
            .ok_or("Enter when the radio is cut (s after ignition).")?;
        r.insert("radio_cut_s".into(), json!(cut));
    }
    if !f.preset.is_empty() {
        r.insert("preset".into(), json!(f.preset));
    }
    Ok(Value::Object(r))
}

/// The radio loss choices: the station's list, plus the form's own value
/// (the station's default, else 0 %) when the list lacks it or is missing,
/// so the select always shows the chosen value.
pub(crate) fn loss_choices(catalog: &Value, current: &str) -> Vec<f64> {
    let mut choices: Vec<f64> = catalog["radio_loss_pct"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(Value::as_f64)
                .filter(|v| v.is_finite())
                .collect()
        })
        .unwrap_or_default();
    if let Ok(value) = current.trim().parse::<f64>()
        && value.is_finite()
        && !choices.contains(&value)
    {
        choices.push(value);
        choices.sort_by(f64::total_cmp);
    }
    choices
}

#[cfg(test)]
mod tests {
    use super::*;

    fn catalog() -> Value {
        crate::backend_contract::fixture("sim/catalog")
    }

    #[test]
    fn the_defaults_and_the_models_are_the_stations() {
        let c = catalog();
        let f = Form::from_catalog(&c);
        let default = c["motor_models"]
            .as_array()
            .unwrap()
            .iter()
            .find(|m| m["default"] == true)
            .unwrap();
        assert_eq!(f.motor_model, default["id"].as_str().unwrap());
        assert_eq!(f.kind, "flight");
        assert_eq!(f.radio_loss_pct, "0");
        let r = build(&f, &c).unwrap();
        assert_eq!(r["kind"], "flight");
        assert!(r.get("wind").is_none(), "the planner's weather unless set");
        assert!(r["target_apogee_m"].as_f64().unwrap() > 0.0);
    }

    #[test]
    fn the_radio_loss_select_always_holds_the_chosen_value() {
        let c = catalog();
        let f = Form::from_catalog(&c);
        let station = loss_choices(&c, &f.radio_loss_pct);
        assert!(station.contains(&0.0));
        // No list from the station: the default alone, not an empty select.
        let bare = json!({"motor_models": [{"id": "only", "default": true}]});
        let f = Form::from_catalog(&bare);
        assert_eq!(loss_choices(&bare, &f.radio_loss_pct), vec![0.0]);
        // A preset's value outside the list is added in order.
        let listed = json!({"radio_loss_pct": [0.0, 10.0, 50.0]});
        assert_eq!(loss_choices(&listed, "30"), vec![0.0, 10.0, 30.0, 50.0]);
        assert_eq!(loss_choices(&listed, "10"), vec![0.0, 10.0, 50.0]);
    }

    #[test]
    fn planning_targets_start_a_run_at_their_fill() {
        let mut c = catalog();
        c["defaults"]["fill_kg"] = serde_json::json!(7.4);
        c["defaults"]["supercharge_psi"] = serde_json::json!(640.0);
        let f = Form::from_catalog(&c);
        assert_eq!(f.fill_by, "fill");
        assert_eq!(f.fill_kg, "7.4");
        assert_eq!(f.supercharge_psi, "640");
        let r = build(&f, &c).unwrap();
        assert_eq!(r["fill_kg"].as_f64(), Some(7.4));
        // Without them, the target apogee as before.
        assert_eq!(Form::from_catalog(&catalog()).fill_by, "target");
    }

    #[test]
    fn inputs_are_checked_and_a_curve_model_needs_its_csv() {
        let c = catalog();
        let mut f = Form::from_catalog(&c);
        f.fill_by = "fill".into();
        f.fill_kg = "8.2".into();
        f.set_wind = true;
        f.wind_mps = "6".into();
        f.wind_from_deg = "250".into();
        f.radio_loss_pct = "30".into();
        f.cut = true;
        f.cut_s = "40".into();
        let r = build(&f, &c).unwrap();
        assert_eq!(r["fill_kg"], 8.2);
        assert_eq!(r["wind"]["from_deg"], 250.0);
        assert_eq!(r["radio_loss_pct"], 30.0);
        assert_eq!(r["radio_cut_s"], 40.0);
        f.fill_kg = "eight".into();
        assert!(build(&f, &c).unwrap_err().contains("not a number"));
        f.fill_kg = "900".into();
        assert!(build(&f, &c).is_err());
        f.fill_kg = "8".into();
        f.motor_model = "curve".into();
        assert!(build(&f, &c).unwrap_err().contains("CSV"));
        f.csv = "0,0\n1,1000\n".into();
        assert_eq!(build(&f, &c).unwrap()["thrust_curve_csv"], "0,0\n1,1000\n");
    }

    #[test]
    fn a_preset_fills_the_form() {
        let c = catalog();
        let preset = c["presets"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["request"]["radio_cut_s"].is_number())
            .unwrap()
            .clone();
        let f = Form::with_preset(&c, &preset);
        assert!(f.cut);
        assert_eq!(f.preset, preset["name"].as_str().unwrap());
        let gt = c["presets"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["request"]["kind"] == "ground_test")
            .unwrap()
            .clone();
        assert_eq!(Form::with_preset(&c, &gt).kind, "ground_test");
    }
}
