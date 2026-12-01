//! Native macOS host for registered foreground services.

mod ports;
mod process_tree;
mod shutdown;
mod token;
pub use token::harden_runtime_token_permissions;
pub(crate) use token::write_new_token;

use std::fmt::Write;
use std::fs::File;
use std::io::{self, Read};
use std::path::Path;
use std::sync::Arc;

use crate::application::{
    HealthProbe, RegistryBuildError, ServiceLogSink, ServiceRegistration, ServiceRegistry,
};
use ports::MacPortInspector;
use process_tree::MacProcessSpawner;
pub use shutdown::{HostShutdown, install_shutdown};

pub type HostRegistry = ServiceRegistry<MacProcessSpawner, MacPortInspector>;
pub type HostTokenPermissionError = io::Error;
pub type HostShutdownError = io::Error;

/// Builds the host registry with native process and port observation.
///
/// # Errors
///
/// Returns the shared registry validation error for duplicate services.
pub fn create_registry(
    registrations: Vec<ServiceRegistration>,
    health_probe: Arc<dyn HealthProbe>,
    log_sink: Arc<dyn ServiceLogSink>,
) -> Result<HostRegistry, RegistryBuildError> {
    HostRegistry::new(
        registrations,
        MacProcessSpawner(log_sink),
        MacPortInspector,
        health_probe,
    )
}

/// Generates a 256-bit control token from the system random device.
///
/// # Errors
///
/// Returns an I/O error if the device cannot provide 32 bytes.
pub fn generate_control_token() -> io::Result<String> {
    let mut bytes = [0u8; 32];
    File::open("/dev/urandom")?.read_exact(&mut bytes)?;
    let mut token = String::with_capacity(64);
    for byte in bytes {
        write!(token, "{byte:02x}").expect("writing to String");
    }
    Ok(token)
}

/// Atomically renames a file on the same filesystem.
///
/// # Errors
///
/// Returns the filesystem error if the rename fails.
pub fn atomic_replace_file(source: &Path, destination: &Path) -> io::Result<()> {
    std::fs::rename(source, destination)
}
