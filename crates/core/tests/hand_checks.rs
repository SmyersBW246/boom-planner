//! Handoff section 6. These must pass before anything is built on the core.
use boom_core::atmosphere::{standard, standard_height, standard_profile, wind_components};
use boom_core::cutoff::headwind;
use boom_core::*;

const CRUISE: f64 = 13_716.0; // 45,000 ft, in the isothermal layer

/// Wind blowing FROM `from` at `speed`, growing linearly from calm at the ground.
fn sheared(ground: f64, speed: f64, from: f64) -> Profile {
    standard_profile(ground, 100.0, move |z| {
        let f = (z - ground) / (CRUISE - ground);
        wind_components(speed * f, from)
    })
}
fn limit(p: &Profile, ground: f64, heading: f64, b: Buffer) -> Limit {
    Column::new(p, ground, CRUISE).unwrap().limit(heading, b)
}
fn close(got: f64, want: f64, tol: f64) {
    assert!((got - want).abs() <= tol, "got {got:.5}, wanted {want}");
}
const NONE: Buffer = Buffer::Fixed(0.0);

#[test]
fn sound_speeds() {
    close(sound_speed(216.65), 295.07, 0.005);
    close(sound_speed(288.15), 340.29, 0.005);
}
#[test]
fn no_wind_sea_level() {
    close(limit(&sheared(0.0, 0.0, 0.0), 0.0, 90.0, NONE).mach_cutoff, 1.153, 0.0005);
}
#[test]
fn headwind_20() {
    // Flying east into wind from the east.
    let l = limit(&sheared(0.0, 20.0, 90.0), 0.0, 90.0, NONE);
    close(l.headwind0, 20.0, 1e-9);
    close(l.mach_cutoff, 1.221, 0.0005);
}
#[test]
fn tailwind_20() {
    close(limit(&sheared(0.0, 20.0, 270.0), 0.0, 90.0, NONE).mach_cutoff, 1.085, 0.0006);
}
#[test]
fn denver_ground() {
    close(limit(&sheared(1_611.0, 0.0, 0.0), 1_611.0, 90.0, NONE).mach_cutoff, 1.132, 0.0005);
}
#[test]
fn buffer_682() {
    let p = sheared(0.0, 0.0, 0.0);
    close(limit(&p, 0.0, 90.0, Buffer::Fixed(682.0)).mach_buffered.unwrap(), 1.144, 0.0005);
}
#[test]
fn buffer_from_signal_length() {
    // L = 60 m, R about 88 km gives about 682 m (handoff section 6).
    let p = sheared(0.0, 0.0, 0.0);
    let l = limit(&p, 0.0, 90.0, Buffer::Signal(60.0));
    close(l.z_safe.unwrap(), 682.0, 10.0);
    // Published worked example: L = 39.6 m, 517 m (NASA CR-2167, App. D).
    let l = limit(&p, 0.0, 90.0, Buffer::Signal(39.6));
    close(l.z_safe.unwrap(), 517.0, 5.0);
}
#[test]
fn standard_atmosphere_table() {
    // US Standard Atmosphere 1976: 22,632 Pa at 11 km, 5,474.9 Pa at 20 km.
    close(standard(11_000.0).p, 22_632.0, 3.0);
    close(standard(20_000.0).p, 5_474.9, 2.0);
    close(standard_height(standard(13_716.0).p), 13_716.0, 0.01);
}
#[test]
fn wind_from_convention() {
    let (e, n) = wind_components(10.0, 270.0); // westerly blows toward east
    close(e, 10.0, 1e-9);
    close(n, 0.0, 1e-9);
    let l = Level { east: e, north: n, ..standard(0.0) };
    close(headwind(&l, 270.0), 10.0, 1e-9);
}
