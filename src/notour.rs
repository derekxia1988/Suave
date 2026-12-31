//! In place of the tour, where Suave is built without it: nobody who uses Suave needs it, and the program is smaller without it.
use crate::shell::Shell;
use std::time::Duration;

/// There is none.
pub enum Tour {}
impl Tour {
    pub fn new(_: &str, _: Option<&str>, _: Option<&str>) -> Self {
        eprintln!("This Suave was built without its tour: cargo build --features tour");
        std::process::exit(1)
    }
    pub fn patience(&self) -> u32 {
        match *self {}
    }
    pub fn nap(&self, _: Duration) -> Duration {
        match *self {}
    }
    pub fn step(&mut self, _: &mut Shell) {
        match *self {}
    }
    pub fn spoilt(&mut self, _: &windows::core::Error) {}
    pub fn frame(&mut self, _: Option<Duration>, _: [f32; 4]) {
        match *self {}
    }
    pub fn report(&self) {
        match *self {}
    }
}
