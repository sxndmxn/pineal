use std::fmt;

#[must_use]
pub fn apply_easing(progress: f64, easing: &str) -> f64 {
    let progress = progress.clamp(0.0, 1.0);
    match easing {
        "linear" => progress,
        "ease_in" => progress * progress,
        "ease_out" => progress * (2.0 - progress),
        "ease_in_out" => {
            if progress < 0.5 {
                2.0 * progress * progress
            } else {
                2.0f64.mul_add(-progress, 4.0).mul_add(progress, -1.0)
            }
        }
        "sine" => (1.0 - (progress * std::f64::consts::PI).cos()) / 2.0,
        "smooth" => progress * progress * 2.0f64.mul_add(-progress, 3.0),
        "smoother" => {
            progress * progress * progress * progress.mul_add(6.0f64.mul_add(progress, -15.0), 10.0)
        }
        custom => parse_cubic_bezier(custom).map_or(progress, |points| {
            eval_cubic_bezier(progress, points).clamp(0.0, 1.0)
        }),
    }
}

#[must_use]
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "validated Kelvin endpoints and clamped easing keep the rounded result in u16"
)]
pub fn interpolate(start: u16, end: u16, progress: f64, easing: &str) -> u16 {
    let eased = apply_easing(progress, easing);
    let start = f64::from(start);
    let end = f64::from(end);
    start.mul_add(1.0 - eased, end * eased).round() as u16
}

/// Validate a named or cubic-Bezier easing expression.
///
/// # Errors
///
/// Returns an error for unknown names or invalid Bezier control points.
pub fn validate_easing(easing: &str) -> Result<(), EasingError> {
    match easing {
        "linear" | "ease_in" | "ease_out" | "ease_in_out" | "sine" | "smooth" | "smoother" => {
            Ok(())
        }
        custom => {
            let [x1, y1, x2, y2] = parse_cubic_bezier(custom).ok_or(EasingError(
                "expected a named curve or cubic_bezier(x1,y1,x2,y2)",
            ))?;
            if !(0.0..=1.0).contains(&x1)
                || !(0.0..=1.0).contains(&x2)
                || !y1.is_finite()
                || !y2.is_finite()
            {
                return Err(EasingError(
                    "Bezier x coordinates must be in 0..=1 and y coordinates must be finite",
                ));
            }
            Ok(())
        }
    }
}

#[derive(Debug)]
pub struct EasingError(&'static str);

impl fmt::Display for EasingError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0)
    }
}

impl std::error::Error for EasingError {}

fn parse_cubic_bezier(value: &str) -> Option<[f64; 4]> {
    let inner = value
        .trim()
        .strip_prefix("cubic_bezier(")?
        .strip_suffix(')')?;
    let mut parts = inner.split(',').map(str::trim);
    let result = [
        parts.next()?.parse().ok()?,
        parts.next()?.parse().ok()?,
        parts.next()?.parse().ok()?,
        parts.next()?.parse().ok()?,
    ];
    parts.next().is_none().then_some(result)
}

fn eval_cubic_bezier(x: f64, [x1, y1, x2, y2]: [f64; 4]) -> f64 {
    let cx = 3.0 * x1;
    let bx = 3.0f64.mul_add(x2 - x1, -cx);
    let ax = 1.0 - cx - bx;
    let cy = 3.0 * y1;
    let by = 3.0f64.mul_add(y2 - y1, -cy);
    let ay = 1.0 - cy - by;

    let mut parameter = x;
    for _ in 0..8 {
        let sample = ax.mul_add(parameter, bx).mul_add(parameter, cx) * parameter;
        let derivative = (3.0 * ax)
            .mul_add(parameter, 2.0 * bx)
            .mul_add(parameter, cx);
        if derivative.abs() < 1e-12 {
            break;
        }
        parameter -= (sample - x) / derivative;
    }
    parameter = parameter.clamp(0.0, 1.0);
    ay.mul_add(parameter, by).mul_add(parameter, cy) * parameter
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn smoothstep_has_expected_points() {
        assert!((apply_easing(0.0, "smooth") - 0.0).abs() < f64::EPSILON);
        assert!((apply_easing(0.5, "smooth") - 0.5).abs() < f64::EPSILON);
        assert!((apply_easing(1.0, "smooth") - 1.0).abs() < f64::EPSILON);
    }

    #[test]
    fn interpolation_uses_easing() {
        assert_eq!(interpolate(6500, 1500, 0.5, "smooth"), 4000);
    }

    #[test]
    fn invalid_easing_is_rejected() {
        assert!(validate_easing("wat").is_err());
        assert!(validate_easing("cubic_bezier(2,0,1,1)").is_err());
    }

    #[test]
    fn valid_bezier_is_accepted() {
        assert!(validate_easing("cubic_bezier(0.25,0.1,0.25,1)").is_ok());
    }
}
