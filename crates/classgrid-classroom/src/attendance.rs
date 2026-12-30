//! Attendance Register (F5) with Vietnamese Excel-compatible UTF-8 BOM CSV export.

use std::collections::BTreeMap;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AttendanceEntry {
    pub machine_id: String,
    pub computer_name: String,
    pub student_name: String,
    pub student_code: String,
    pub class_name: String,
    pub signed_in_unix: u64,
}

#[derive(Debug, Default, Clone)]
pub struct AttendanceRegister {
    session_id: String,
    title: String,
    entries: BTreeMap<String, AttendanceEntry>,
}

impl AttendanceRegister {
    pub fn start_session(session_id: impl Into<String>, title: impl Into<String>) -> Self {
        Self {
            session_id: session_id.into(),
            title: title.into(),
            entries: BTreeMap::new(),
        }
    }

    pub fn record_sign_in(&mut self, entry: AttendanceEntry) {
        self.entries.insert(entry.machine_id.clone(), entry);
    }

    pub fn student_name_for(&self, machine_id: &str) -> Option<&str> {
        self.entries.get(machine_id).map(|e| e.student_name.as_str())
    }

    pub fn signed_in_count(&self) -> usize {
        self.entries.len()
    }

    pub fn session_id(&self) -> &str {
        &self.session_id
    }

    pub fn title(&self) -> &str {
        &self.title
    }

    /// Exports attendance sheet as UTF-8 with BOM (`\u{FEFF}`) so Microsoft Excel on Windows
    /// renders Vietnamese diacritics (`Nguyễn Văn A`) cleanly without mojibake.
    pub fn export_excel_csv(&self) -> String {
        let mut out = String::from("\u{FEFF}MachineID,ComputerName,StudentName,StudentCode,ClassName,SignedInUnix\n");
        for e in self.entries.values() {
            out.push_str(&format!(
                "{},{},{},{},{},{}\n",
                csv_escape(&e.machine_id),
                csv_escape(&e.computer_name),
                csv_escape(&e.student_name),
                csv_escape(&e.student_code),
                csv_escape(&e.class_name),
                e.signed_in_unix
            ));
        }
        out
    }
}

pub(crate) fn csv_escape(s: &str) -> String {
    if s.contains(',') || s.contains('"') || s.contains('\n') {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}
