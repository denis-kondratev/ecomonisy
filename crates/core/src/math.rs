//! Функции, результат которых в стандартной библиотеке зависит от платформы.
//! `libm` считает их одинаково в консоли и в браузере.

pub fn pow(x: f64, y: f64) -> f64 {
    libm::pow(x, y)
}

pub fn exp(x: f64) -> f64 {
    libm::exp(x)
}

pub fn ln(x: f64) -> f64 {
    libm::log(x)
}

pub fn cos(x: f64) -> f64 {
    libm::cos(x)
}
