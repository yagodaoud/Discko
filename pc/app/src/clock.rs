//! Local time without heavy dependencies, and the rest clock layer.

use egui::{Align2, Color32, Rect, pos2};

use crate::fonts;

#[derive(Clone, Copy, Debug)]
pub struct LocalTime {
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
    /// 0 = Sunday .. 6 = Saturday
    pub weekday: u8,
    pub day: u8,
    /// 1..=12
    pub month: u8,
}

impl LocalTime {
    pub fn now() -> Self {
        now_local()
    }

    pub fn hh_mm(&self) -> String {
        if base::language::twelve_hours() {
            return format!("{}:{:02}", (self.hour + 11) % 12 + 1, self.minute);
        }
        self.hh_mm_24()
    }

    pub fn hh_mm_24(&self) -> String {
        format!("{:02}:{:02}", self.hour, self.minute)
    }

    pub fn date(&self) -> String {
        if !base::language::english() {
            return self.date_pt_br();
        }
        const DAYS: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
        const MONTHS: [&str; 12] = [
            "January", "February", "March", "April", "May", "June", "July", "August", "September", "October",
            "November", "December",
        ];
        let m = MONTHS[self.month.saturating_sub(1).min(11) as usize];
        format!("{}, {m} {}", DAYS[(self.weekday as usize).min(6)], self.day)
    }

    pub fn date_pt_br(&self) -> String {
        const DAYS: [&str; 7] = [
            "domingo",
            "segunda-feira",
            "terça-feira",
            "quarta-feira",
            "quinta-feira",
            "sexta-feira",
            "sábado",
        ];
        const MONTHS: [&str; 12] = [
            "janeiro",
            "fevereiro",
            "março",
            "abril",
            "maio",
            "junho",
            "julho",
            "agosto",
            "setembro",
            "outubro",
            "novembro",
            "dezembro",
        ];
        let d = DAYS[(self.weekday as usize).min(6)];
        let m = MONTHS[self.month.saturating_sub(1).min(11) as usize];
        format!("{d}, {} de {m}", self.day)
    }

    pub fn secs_until_next_minute(&self) -> u64 {
        (60u64.saturating_sub(self.second as u64)).max(1)
    }
}

#[cfg(unix)]
fn now_local() -> LocalTime {
    unsafe {
        let t = libc::time(std::ptr::null_mut());
        let mut tm: libc::tm = std::mem::zeroed();
        libc::localtime_r(&t, &mut tm);
        LocalTime {
            hour: tm.tm_hour.clamp(0, 23) as u8,
            minute: tm.tm_min.clamp(0, 59) as u8,
            second: tm.tm_sec.clamp(0, 59) as u8,
            weekday: tm.tm_wday.clamp(0, 6) as u8,
            day: tm.tm_mday.clamp(1, 31) as u8,
            month: (tm.tm_mon + 1).clamp(1, 12) as u8,
        }
    }
}

#[cfg(windows)]
#[repr(C)]
struct SystemTime {
    w_year: u16,
    w_month: u16,
    w_day_of_week: u16,
    w_day: u16,
    w_hour: u16,
    w_minute: u16,
    w_second: u16,
    w_milliseconds: u16,
}

#[cfg(windows)]
#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetLocalTime(lp_system_time: *mut SystemTime);
}

#[cfg(windows)]
fn now_local() -> LocalTime {
    unsafe {
        let mut st: SystemTime = std::mem::zeroed();
        GetLocalTime(&mut st);
        LocalTime {
            hour: st.w_hour.min(23) as u8,
            minute: st.w_minute.min(59) as u8,
            second: st.w_second.min(59) as u8,
            weekday: st.w_day_of_week.min(6) as u8,
            day: st.w_day.clamp(1, 31) as u8,
            month: st.w_month.clamp(1, 12) as u8,
        }
    }
}

#[cfg(not(any(unix, windows)))]
fn now_local() -> LocalTime {
    LocalTime {
        hour: 21,
        minute: 30,
        second: 0,
        weekday: 3,
        day: 30,
        month: 12,
    }
}

/// Draws the rest clock, darkening the room.
pub fn draw_rest_clock(
    ui: &egui::Ui,
    rect: Rect,
    time: LocalTime,
    paused_track: Option<(&str, &str)>,
    alpha: f32,
) {
    if alpha <= 0.01 {
        return;
    }
    let painter = ui.painter();
    let veil_a = (alpha * 224.0).round() as u8;
    painter.rect_filled(rect, 0.0, Color32::from_rgba_unmultiplied(8, 8, 8, veil_a));

    let clock_size = (rect.width().min(rect.height()) * 0.24).clamp(84.0, 180.0);
    let center = rect.center();
    let main_col = Color32::from_rgba_unmultiplied(245, 243, 238, (alpha * 242.0).round() as u8);
    let sub_col = Color32::from_rgba_unmultiplied(179, 179, 179, (alpha * 210.0).round() as u8);
    let hint_col = Color32::from_rgba_unmultiplied(130, 130, 130, (alpha * 185.0).round() as u8);

    painter.text(
        pos2(center.x, center.y - clock_size * 0.08),
        Align2::CENTER_CENTER,
        time.hh_mm(),
        fonts::bold(clock_size),
        main_col,
    );

    painter.text(
        pos2(center.x, center.y + clock_size * 0.56),
        Align2::CENTER_CENTER,
        time.date(),
        fonts::semibold((clock_size * 0.14).clamp(15.0, 22.0)),
        sub_col,
    );

    if let Some((title, artist)) = paused_track {
        if !title.is_empty() {
            let song = if artist.is_empty() { title.to_string() } else { format!("{title} — {artist}") };
            let line = base::tr1("Em pausa · {}", song);
            painter.text(
                pos2(center.x, rect.bottom() - 42.0),
                Align2::CENTER_CENTER,
                line,
                fonts::regular(13.0),
                hint_col,
            );
        }
    }
}
