# FlightForge UI contract

These three descriptions and their sample inputs are invented. They exercise current, older and newer worker descriptions. The Rust tests in crates/gs-sim-core open each description, edit the form and compare the page state. Public UI builds use the local crate. They have no dependency on the engine repository.

The worker defines groups, controls, choices, result labels, units and graph columns. A new field of a known kind appears in the form. An unsupported kind has a visible reason. A change that renames a field or changes its meaning requires a major protocol version. For an additive change, update the description and keep testing the older sample.

The native UI can pin a revision of this repository when its host is integrated. A Dioxus browser preview includes the same station components and uses invented replies. Weather parsing tests in this repository also use invented readings.
