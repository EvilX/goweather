use std::f64::consts::{FRAC_PI_2, PI, TAU};

use gtk::prelude::*;

/// Draws the moon as it looks from the given latitude.
pub fn moon(phase: f64, latitude: f64, size: i32) -> gtk::DrawingArea {
    let area = gtk::DrawingArea::builder()
        .content_width(size)
        .content_height(size)
        .valign(gtk::Align::Center)
        .build();
    area.set_draw_func(move |_, cr, width, height| {
        let radius = f64::from(width.min(height)) / 2.0 - 1.0;
        cr.translate(f64::from(width) / 2.0, f64::from(height) / 2.0);

        // The lit part is bright in both themes; the text colour would invert the moon.
        cr.set_source_rgb(0.27, 0.29, 0.36);
        cr.arc(0.0, 0.0, radius, 0.0, TAU);
        let _ = cr.fill();

        // The waxing moon is lit on the right in the north and on the left in the south.
        let waxing = phase <= 0.5;
        if waxing != (latitude >= 0.0) {
            cr.scale(-1.0, 1.0);
        }
        let terminator = (phase * TAU).cos() * radius;
        cr.set_source_rgb(0.97, 0.95, 0.88);
        cr.arc(0.0, 0.0, radius, -FRAC_PI_2, FRAC_PI_2);
        for step in 0..=32 {
            let angle = FRAC_PI_2 - PI * f64::from(step) / 32.0;
            cr.line_to(terminator * angle.cos(), radius * angle.sin());
        }
        let _ = cr.fill();
    });
    area
}
