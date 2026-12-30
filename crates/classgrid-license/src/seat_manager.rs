use std::collections::HashMap;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::{verify_license_signature_only, LicenseError, LicensePayload};

/// A single active floating seat allocated to a Student machine on the LAN.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActiveSeat {
    pub seat_index: u32,
    pub machine_id: String,
    pub last_seen_unix: u64,
    pub lease_expires_unix: u64,
}

/// Teacher-side Floating LAN Seat Manager (no Internet required).
/// Allocates `seat_index` in `1..=max_seats`, automatically reclaims expired seats
/// when student PCs power off, and prevents exceeding the licensed seat count.
#[derive(Debug)]
pub struct SeatManager {
    max_seats: u32,
    lease_duration_secs: u64,
    vendor_license_token: String,
    seats_by_machine: HashMap<String, ActiveSeat>,
}

impl SeatManager {
    pub fn new(max_seats: u32, lease_duration_secs: u64, vendor_license_token: String) -> Self {
        Self {
            max_seats,
            lease_duration_secs,
            vendor_license_token,
            seats_by_machine: HashMap::new(),
        }
    }

    pub fn max_seats(&self) -> u32 {
        self.max_seats
    }

    pub fn active_count(&self, now_unix: u64) -> usize {
        self.seats_by_machine
            .values()
            .filter(|s| s.lease_expires_unix > now_unix)
            .count()
    }

    /// Reclaims seats whose lease expired (e.g., student machine turned off).
    pub fn prune_expired(&mut self, now_unix: u64) {
        self.seats_by_machine
            .retain(|_, seat| seat.lease_expires_unix > now_unix);
    }

    /// Allocates or renews a floating seat for `machine_id`.
    pub fn acquire_or_renew(
        &mut self,
        machine_id: &str,
        now_unix: u64,
    ) -> Result<ActiveSeat, LicenseError> {
        self.prune_expired(now_unix);

        if let Some(existing) = self.seats_by_machine.get_mut(machine_id) {
            existing.last_seen_unix = now_unix;
            existing.lease_expires_unix = now_unix + self.lease_duration_secs;
            return Ok(existing.clone());
        }

        // Find lowest free seat_index in 1..=max_seats
        let mut used = vec![false; (self.max_seats as usize) + 1];
        for seat in self.seats_by_machine.values() {
            if (seat.seat_index as usize) < used.len() {
                used[seat.seat_index as usize] = true;
            }
        }

        let free_index = (1..=self.max_seats)
            .find(|&idx| !used[idx as usize])
            .ok_or(LicenseError::SeatLimitExceeded {
                max_seats: self.max_seats,
            })?;

        let seat = ActiveSeat {
            seat_index: free_index,
            machine_id: machine_id.to_string(),
            last_seen_unix: now_unix,
            lease_expires_unix: now_unix + self.lease_duration_secs,
        };
        self.seats_by_machine
            .insert(machine_id.to_string(), seat.clone());
        Ok(seat)
    }

    pub fn release(&mut self, machine_id: &str) {
        self.seats_by_machine.remove(machine_id);
    }

    pub fn vendor_license_token(&self) -> &str {
        &self.vendor_license_token
    }
}

/// Student-side Dual-Side Enforcement:
/// Even if an attacker patches `ClassGrid.Teacher.exe` to bypass `max_seats`,
/// each Student Agent independently verifies the vendor's Ed25519 signature on
/// the license token and rejects any `seat_index` outside `1..=payload.max_seats`.
pub fn verify_seat_lease_student_side(
    vendor_license_token: &str,
    vendor_public_key: &ed25519_dalek::VerifyingKey,
    assigned_seat_index: u32,
    now_unix: u64,
) -> Result<LicensePayload, LicenseError> {
    let payload = verify_license_signature_only(vendor_license_token, vendor_public_key)?;

    if payload.expires_at > 0 && now_unix > payload.expires_at {
        return Err(LicenseError::Expired {
            expires_at: payload.expires_at,
        });
    }

    if assigned_seat_index == 0 || assigned_seat_index > payload.max_seats {
        return Err(LicenseError::SeatLimitExceeded {
            max_seats: payload.max_seats,
        });
    }

    Ok(payload)
}

/// Clock-Rollback Guard for Subscription licenses.
/// Automatically bypassed for Perpetual licenses (`expires_at == 0`) so disk-freeze
/// software (Deep Freeze / Shadow Defender) never causes false lockouts on reboot.
pub fn check_clock_rollback(
    payload: &LicensePayload,
    high_water_mark_unix: u64,
    now_unix: u64,
) -> Result<(), LicenseError> {
    if payload.expires_at == 0 {
        return Ok(());
    }
    const ROLLBACK_TOLERANCE_SECS: u64 = 24 * 3600;
    if high_water_mark_unix > now_unix + ROLLBACK_TOLERANCE_SECS {
        return Err(LicenseError::ClockRollbackDetected {
            high_water_mark_unix,
            now_unix,
        });
    }
    Ok(())
}

pub fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}
