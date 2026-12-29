// Oprs -- process monitor for Linux
// Copyright (C) 2020-2025  Laurent Pelecq
//
// This program is free software: you can redistribute it and/or modify
// it under the terms of the GNU General Public License as published by
// the Free Software Foundation, either version 3 of the License, or
// (at your option) any later version.
//
// This program is distributed in the hope that it will be useful,
// but WITHOUT ANY WARRANTY; without even the implied warranty of
// MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
// GNU General Public License for more details.
//
// You should have received a copy of the GNU General Public License
// along with this program.  If not, see <https://www.gnu.org/licenses/>.

const KILO_U: u64 = 1000;
const KILO_F: f64 = 1000.0;
const MEGA_F: f64 = KILO_F * KILO_F;
const GIGA_F: f64 = MEGA_F * KILO_F;
const TERA_F: f64 = GIGA_F * KILO_F;

fn kilo_f(value: f64) -> String {
    format!("{:.2} K", value / KILO_F)
}

fn mega_f(value: f64) -> String {
    format!("{:.2} M", value / MEGA_F)
}

fn giga_f(value: f64) -> String {
    format!("{:.2} G", value / GIGA_F)
}

fn tera_f(value: f64) -> String {
    format!("{:.2} T", value / TERA_F)
}

fn identity(value: u64) -> String {
    format!("{value}")
}

/// Format a byte count using a decimal unit.
pub fn size(value: u64) -> String {
    if value < KILO_U {
        identity(value)
    } else {
        let fvalue = value as f64;
        if fvalue < MEGA_F {
            kilo_f(fvalue)
        } else if fvalue < GIGA_F {
            mega_f(fvalue)
        } else if fvalue < TERA_F {
            giga_f(fvalue)
        } else {
            tera_f(fvalue)
        }
    }
}

#[cfg(test)]
mod tests {

    #[test]
    fn test_size() {
        assert_eq!("512", super::size(512));
        assert_eq!("1.00 K", super::size(1_000));
        assert_eq!("1.00 M", super::size(1_000_000));
        assert_eq!("1.00 G", super::size(1_000_000_000));
        assert_eq!("1.00 T", super::size(1_000_000_000_000));
    }
}
