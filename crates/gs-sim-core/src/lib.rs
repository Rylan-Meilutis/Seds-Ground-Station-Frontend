// Copyright (c) 2026 Rylan Meilutis. SPDX-License-Identifier: GPL-2.0-or-later

//! Page logic of the simulation pages, shared by every user interface.
//! It must also run in browsers and on phones, so it has no files, threads, processes, clock or network.
//! The app passes in what it received and sends what it gets back.

pub mod api;
pub mod archive;
pub mod form;
pub mod map;
pub mod pin;
pub mod run;
pub mod settings;
pub mod site;
