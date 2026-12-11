//! Fallback top-bar item when the companion GNOME extension isn't running: a
//! chip icon plus a "64% 88° · 58%" label (StatusNotifierItem via ksni;
//! Tauri's own tray gets no clicks on Linux). Activating it toggles the
//! popover, and the menu has Refresh, Settings and Quit.

use crate::popover;
use ksni::menu::{MenuItem, StandardItem};
use tauri::AppHandle;
use tiny_skia::{Color, FillRule, Paint, PathBuilder, Pixmap, Rect, Stroke, Transform};

pub struct MonitorTray {
	pub app: AppHandle,
	pub label: String,
	pub tooltip: String,
	/// Worst level among CPU, temperature and RAM: tints the icon.
	pub level: &'static str,
	/// True while the companion GNOME extension shows the button instead.
	pub hidden: bool,
}

impl ksni::Tray for MonitorTray {
	fn id(&self) -> String {
		crate::settings::APP.into()
	}

	fn title(&self) -> String {
		"System monitor".into()
	}

	fn status(&self) -> ksni::Status {
		if self.hidden {
			ksni::Status::Passive
		} else {
			ksni::Status::Active
		}
	}

	fn icon_pixmap(&self) -> Vec<ksni::Icon> {
		[22, 32, 48].into_iter().map(|size| draw_chip(size, self.level)).collect()
	}

	fn x_ayatana_label(&self) -> String {
		self.label.clone()
	}

	fn tool_tip(&self) -> ksni::ToolTip {
		ksni::ToolTip { title: "System monitor".into(), description: self.tooltip.clone(), ..Default::default() }
	}

	fn activate(&mut self, _x: i32, _y: i32) {
		popover::set_anchor(&self.app, 0);
		popover::toggle(&self.app, popover::View::Main);
	}

	fn menu(&self) -> Vec<MenuItem<Self>> {
		vec![
			StandardItem {
				label: "Refresh".into(),
				activate: Box::new(|tray: &mut Self| crate::request_refresh(&tray.app)),
				..Default::default()
			}
			.into(),
			StandardItem {
				label: "Settings…".into(),
				activate: Box::new(|tray: &mut Self| popover::show(&tray.app, popover::View::Settings)),
				..Default::default()
			}
			.into(),
			MenuItem::Separator,
			StandardItem {
				label: "Quit".into(),
				activate: Box::new(|tray: &mut Self| tray.app.exit(0)),
				..Default::default()
			}
			.into(),
		]
	}
}

pub fn level_color(level: &str) -> u32 {
	match level {
		"red" => 0xf87171,
		"amber" => 0xfbbf24,
		_ => 0xffffff,
	}
}

fn rgba(hex: u32, alpha: f32) -> Color {
	let [_, r, g, b] = hex.to_be_bytes();
	Color::from_rgba(r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, alpha).unwrap()
}

/// A CPU chip (square with pins and a core) at `size`px, as ARGB32 in
/// network byte order.
pub fn draw_chip(size: u32, level: &str) -> ksni::Icon {
	let mut pixmap = Pixmap::new(size, size).expect("non-zero icon size");
	let unit = size as f32 / 16.0;
	let mut paint = Paint { anti_alias: true, ..Default::default() };
	paint.set_color(rgba(level_color(level), 1.0));
	let stroke = Stroke { width: 1.5 * unit, line_cap: tiny_skia::LineCap::Round, ..Default::default() };
	let transform = Transform::from_scale(unit, unit);

	let mut body = PathBuilder::new();
	body.push_rect(Rect::from_xywh(4.5, 4.5, 7.0, 7.0).unwrap());
	if let Some(path) = body.finish() {
		pixmap.stroke_path(&path, &paint, &Stroke { width: 1.5, ..stroke.clone() }, transform, None);
	}
	let mut pins = PathBuilder::new();
	for offset in [6.5, 9.5] {
		pins.move_to(offset, 2.5);
		pins.line_to(offset, 4.5);
		pins.move_to(offset, 11.5);
		pins.line_to(offset, 13.5);
		pins.move_to(2.5, offset);
		pins.line_to(4.5, offset);
		pins.move_to(11.5, offset);
		pins.line_to(13.5, offset);
	}
	if let Some(path) = pins.finish() {
		pixmap.stroke_path(&path, &paint, &Stroke { width: 1.5, ..stroke }, transform, None);
	}
	let mut core = PathBuilder::new();
	core.push_rect(Rect::from_xywh(6.6, 6.6, 2.8, 2.8).unwrap());
	if let Some(path) = core.finish() {
		pixmap.fill_path(&path, &paint, FillRule::Winding, transform, None);
	}

	let mut data = Vec::with_capacity((size * size * 4) as usize);
	for pixel in pixmap.pixels() {
		let color = pixel.demultiply();
		data.extend_from_slice(&[color.alpha(), color.red(), color.green(), color.blue()]);
	}
	ksni::Icon { width: size as i32, height: size as i32, data }
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn icon_has_argb_bytes() {
		let icon = draw_chip(32, "red");
		assert_eq!(icon.data.len(), 32 * 32 * 4);
		assert!(icon.data.chunks(4).any(|px| px[0] > 0 && px[1] == 0xf8), "something red is drawn");
	}
}
