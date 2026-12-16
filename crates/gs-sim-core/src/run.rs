// Copyright (c) 2026 Rylan Meilutis. SPDX-License-Identifier: GPL-2.0-or-later

//! The pages "New run" and "Run and results".
//! After each action, [`Page::take_lines`] has what the app must send to the worker.

use std::collections::BTreeMap;

use serde_json::{Value, json};

use crate::api::{
    self, Checked, Description, Hello, Input, Message, Motor, MotorDetails, Motors, Problem,
    Progress, Request, Run, Series,
};
use crate::form::{self, Item, Section};
use crate::site::{self, Conditions, Source};

/// Role of the input that takes the pressure of the chosen place.
const SITE_PRESSURE: &str = "site_pressure";

#[derive(Clone, Debug, PartialEq)]
enum Asked {
    Hello,
    Describe,
    Motors,
    Motor,
    Check(u64),
    Submit,
    Watch,
    Cancel,
    Run,
    /// With the id of the graph.
    Series(String),
}

#[derive(Debug, Default)]
pub struct Page {
    pub hello: Option<Hello>,
    pub about: Description,
    pub motors: Vec<Motor>,
    pub motor: Option<MotorDetails>,
    pub kind: String,
    /// What the user entered, by name. Inputs that are not here keep the motor's own value.
    pub typed: BTreeMap<String, String>,
    pub conditions: Conditions,
    /// The last check of exactly these inputs. None while one is under way.
    pub checked: Option<Checked>,
    pub progress: Option<Progress>,
    pub from_saved: bool,
    pub run: Option<Run>,
    /// Curves by graph, or why there are none.
    pub series: BTreeMap<String, Result<Series, String>>,
    /// For the user, until the next action.
    pub error: Option<String>,
    chosen: String,
    submitting: bool,
    next: u64,
    edit: u64,
    asked: BTreeMap<u64, Asked>,
    lines: Vec<String>,
}

impl Page {
    pub fn new(client: &str, profile: &str) -> Self {
        let mut page = Self::default();
        let params =
            json!({"client": client, "api": {"major": 1, "min_minor": 0}, "profile": profile});
        page.ask(Asked::Hello, "system.hello", params);
        page
    }

    /// The lines to send, in this order.
    pub fn take_lines(&mut self) -> Vec<String> {
        std::mem::take(&mut self.lines)
    }

    fn ask(&mut self, what: Asked, method: &str, params: Value) {
        self.next += 1;
        self.asked.insert(self.next, what);
        self.lines.push(api::line(self.next, method, params));
    }

    fn can(&self, capability: &str) -> bool {
        self.hello
            .as_ref()
            .is_some_and(|h| h.capabilities.iter().any(|c| c == capability))
    }

    pub fn sections(&self) -> Vec<Section<'_>> {
        self.motor
            .as_ref()
            .map(|m| form::sections(&self.about, m, &self.kind))
            .unwrap_or_default()
    }

    /// What this app or this FlightForge does not have.
    pub fn missing(&self) -> Vec<String> {
        self.hello
            .as_ref()
            .map(|h| form::missing(&self.about, &h.capabilities, &self.kind))
            .unwrap_or_default()
    }

    /// The input that takes the pressure of the place. Without it there is no map.
    pub fn site_pressure(&self) -> Option<&Input> {
        let sections = self.sections();
        let mut items = sections.iter().flat_map(|s| &s.items).map(|i| i.input);
        items.find(|i| i.role.as_deref() == Some(SITE_PRESSURE) && i.unit == "psia")
    }

    pub fn choose_motor(&mut self, id: &str) {
        self.chosen = id.into();
        self.motor = None;
        self.typed.clear();
        self.changed();
        self.ask(Asked::Motor, "motors.get", json!({"motor": id}));
    }

    pub fn choose_kind(&mut self, id: &str) {
        if self
            .about
            .kinds
            .iter()
            .any(|k| k.id == id && form::refused(k).is_none())
        {
            self.kind = id.into();
            self.changed();
        }
    }

    /// An empty text goes back to the motor's own value.
    pub fn enter(&mut self, name: &str, text: &str, now: &str) {
        if text.trim().is_empty() {
            self.typed.remove(name);
        } else {
            self.typed.insert(name.into(), text.into());
        }
        if self.site_pressure().is_some_and(|i| i.name == name) {
            self.conditions.pressure_psia = form::number(text).map(|value| site::Value {
                value,
                source: Source::Typed,
                from: None,
                time: now.into(),
                fetched: None,
            });
        }
        self.changed();
    }

    /// The location belongs only to requests whose worker stores conditions.
    pub fn supports_places(&self) -> bool {
        self.can("conditions")
    }

    /// Keep a selected map reference in the existing conditions record.
    /// Choosing a place must neither fetch weather nor submit a job.
    pub fn select_place(&mut self, place: site::Place) {
        if !self.supports_places()
            || !(-90.0..=90.0).contains(&place.latitude)
            || !(-180.0..=180.0).contains(&place.longitude)
        {
            return;
        }
        if self.conditions.place.as_ref() == Some(&place) {
            return;
        }
        self.conditions.place = Some(place);
        self.conditions.altitude_m = None;
        self.conditions.update(Conditions::default());
        self.changed();
    }

    /// New weather, or the estimate without it. A typed pressure stays.
    pub fn set_weather(&mut self, weather: Conditions) {
        self.conditions.update(weather);
        self.changed();
    }

    /// Each reason for this input, in display order. The station can return several.
    pub fn problem(&self, item: &Item) -> Option<String> {
        let local = self
            .typed
            .get(&item.input.name)
            .and_then(|text| form::wrong(item, text));
        let reported = self
            .checked
            .iter()
            .flat_map(|check| &check.problems)
            .filter(|problem| problem.field.as_deref() == Some(item.input.name.as_str()))
            .map(|problem| problem.text.as_str());
        let reasons: Vec<_> = local.as_deref().into_iter().chain(reported).collect();
        (!reasons.is_empty()).then(|| reasons.join("\n"))
    }

    /// Problems that belong to no input on the page. They must be shown too.
    pub fn other_problems(&self) -> Vec<&Problem> {
        let sections = self.sections();
        let shown = |name: &str| {
            sections
                .iter()
                .flat_map(|s| &s.items)
                .any(|i| i.input.name == name)
        };
        let problems = self.checked.iter().flat_map(|c| &c.problems);
        problems
            .filter(|p| p.field.as_deref().is_none_or(|f| !shown(f)))
            .collect()
    }

    pub fn can_run(&self) -> bool {
        !self.submitting
            && self.checked.as_ref().is_some_and(|c| c.ok)
            && self.progress.as_ref().is_none_or(|p| p.state.ended())
    }

    /// Only names from the description are sent: FlightForge refuses all others.
    fn request(&self, job: Option<String>) -> Option<Request> {
        let motor = self.motor.as_ref()?;
        let kind = self
            .about
            .kinds
            .iter()
            .find(|k| k.id == self.kind && form::refused(k).is_none())?;
        let mut inputs = BTreeMap::new();
        for item in self.sections().iter().flat_map(|s| &s.items) {
            if let Some(text) = self.typed.get(&item.input.name) {
                inputs.insert(item.input.name.clone(), form::value(item.input, text)?);
            }
        }
        let mut conditions = self.conditions.clone();
        match (self.site_pressure(), &conditions.pressure_psia) {
            // FlightForge computes only with the inputs, so the pressure of the place goes there too.
            (Some(input), Some(pressure)) => {
                inputs.insert(input.name.clone(), json!(pressure.value));
            }
            // A pressure that is not computed with must not be kept with the run.
            _ => conditions.pressure_psia = None,
        }
        let keep = self.can("conditions") && conditions != Conditions::default();
        Some(Request {
            job,
            kind: kind.id.clone(),
            motor: motor.motor.clone(),
            motor_hash: motor.hash.clone(),
            inputs,
            conditions: keep.then_some(conditions),
        })
    }

    fn changed(&mut self) {
        self.edit += 1;
        self.checked = None;
        self.error = None;
        if let Some(request) = self.request(None) {
            self.ask(Asked::Check(self.edit), "job.validate", json!(request));
        }
    }

    /// Starts the run. `id` is new for every click: `j-` and for example a UUID.
    pub fn start(&mut self, id: &str) {
        if !self.can_run() {
            return;
        }
        let Some(request) = self.request(Some(id.into())) else {
            return;
        };
        self.submitting = true;
        // Late answers about the run before must not appear under the new one.
        self.asked
            .retain(|_, what| !matches!(what, Asked::Run | Asked::Series(_) | Asked::Watch));
        self.progress = None;
        self.run = None;
        self.series.clear();
        self.error = None;
        self.ask(Asked::Submit, "job.submit", json!(request));
    }

    pub fn cancel(&mut self) {
        if let Some(job) = self
            .progress
            .as_ref()
            .filter(|p| !p.state.ended())
            .map(|p| p.job.clone())
        {
            self.ask(Asked::Cancel, "job.cancel", json!({"job": job}));
        }
    }

    /// One line from the worker.
    pub fn receive(&mut self, line: &str) {
        let done = match api::read(line) {
            Ok(Message::Event(progress)) => {
                self.progressed(progress);
                Ok(())
            }
            Ok(Message::Answer { id, result }) => match (self.asked.remove(&id), result) {
                (Some(what), Ok(result)) => self.answered(what, result),
                (Some(what), Err(problem)) => {
                    self.refused(what, problem);
                    Ok(())
                }
                (None, _) => Ok(()),
            },
            Ok(Message::Other) => Ok(()),
            Err(text) => Err(text),
        };
        if let Err(text) = done {
            self.error = Some(text);
        }
    }

    fn refused(&mut self, what: Asked, problem: Problem) {
        match what {
            Asked::Check(edit) if edit != self.edit => return,
            Asked::Series(graph) => {
                self.series.insert(graph, Err(problem.text));
                return;
            }
            Asked::Submit => self.submitting = false,
            _ => {}
        }
        self.error = Some(problem.text);
    }

    fn answered(&mut self, what: Asked, result: Value) -> Result<(), String> {
        match what {
            Asked::Hello => {
                let hello: Hello = api::get(result)?;
                if hello.api.split('.').next() != Some("1") {
                    return Err(format!(
                        "This app does not fit FlightForge {}. Update the older of the two.",
                        hello.program
                    ));
                }
                self.hello = Some(hello);
                if !self.can("describe") {
                    return Err(
                        "This FlightForge is too old for this page. Update FlightForge.".into(),
                    );
                }
                self.ask(Asked::Describe, "system.describe", json!({}));
            }
            Asked::Describe => {
                let about: Description = api::get(result)?;
                if about.format != form::FORMAT {
                    return Err("This FlightForge needs a newer app.".into());
                }
                self.about = about;
                let first = self.about.kinds.iter().find(|k| form::refused(k).is_none());
                self.kind = first.map(|k| k.id.clone()).unwrap_or_default();
                self.ask(Asked::Motors, "motors.list", json!({}));
            }
            Asked::Motors => {
                self.motors = api::get::<Motors>(result)?.motors;
                if let Some(first) = self.motors.first().map(|m| m.id.clone()) {
                    self.choose_motor(&first);
                }
            }
            Asked::Motor => {
                let motor: MotorDetails = api::get(result)?;
                // Another motor may have been chosen meanwhile.
                if motor.motor == self.chosen {
                    self.motor = Some(motor);
                    self.changed();
                }
            }
            Asked::Check(edit) => {
                if edit == self.edit {
                    self.checked = Some(api::get(result)?);
                }
            }
            Asked::Submit => {
                self.submitting = false;
                let answer: api::Submitted = api::get(result)?;
                self.from_saved = answer.from_saved;
                self.ask(
                    Asked::Watch,
                    "job.watch",
                    json!({"job": answer.job, "after": 0}),
                );
                self.progress = Some(Progress {
                    job: answer.job,
                    n: 0,
                    state: answer.state,
                    done: 0,
                    total: 1,
                    failed: 0,
                    run: answer.run,
                    reason: None,
                });
            }
            Asked::Watch => self.progressed(api::get::<api::Watched>(result)?.snapshot),
            // The end of the job comes as an event.
            Asked::Cancel => {}
            Asked::Run => {
                let run: Run = api::get(result)?;
                for graph in form::graphs(&self.about, &run.kind)
                    .into_iter()
                    .cloned()
                    .collect::<Vec<_>>()
                {
                    let columns: Vec<_> = graph.columns.iter().map(|c| &c.name).collect();
                    let params = json!({"run": run.run, "columns": columns, "points": 1000});
                    self.ask(Asked::Series(graph.id), "runs.series", params);
                }
                self.run = Some(run);
            }
            Asked::Series(graph) => {
                let series = api::get(result);
                self.series.insert(graph, series);
            }
        }
        Ok(())
    }

    fn progressed(&mut self, new: Progress) {
        let Some(old) = &self.progress else { return };
        // Events can overtake the answer to job.watch. Only newer ones count.
        if new.job != old.job || new.n <= old.n {
            return;
        }
        let ended_now = new.state.ended() && (old.n == 0 || !old.state.ended());
        let run = new.run.clone().filter(|_| ended_now);
        self.progress = Some(new);
        if let Some(run) = run {
            self.ask(Asked::Run, "runs.get", json!({"run": run}));
        }
    }
}
