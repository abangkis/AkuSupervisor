use crate::application::{CapturedLogStream, ServiceLogSink};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread;

const MAX_LOG_BYTES: u64 = 5 * 1024 * 1024;
const LOG_GENERATIONS: usize = 5;

#[derive(Debug)]
pub(crate) struct LogThread {
    pub(crate) path: PathBuf,
    pub(crate) handle: thread::JoinHandle<io::Result<()>>,
}

pub(crate) fn spawn_log_thread(
    mut reader: impl Read + Send + 'static,
    mut writer: RotatingLogWriter,
    service_id: Option<String>,
    log_sink: Option<Arc<dyn ServiceLogSink>>,
    stream: CapturedLogStream,
) -> io::Result<LogThread> {
    let path = writer.path.clone();
    let handle = thread::Builder::new()
        .name("aku-supervisor-log-pump".to_owned())
        .spawn(move || {
            let result = (|| {
                let mut buffer = [0_u8; 8 * 1024];
                loop {
                    let bytes_read = reader.read(&mut buffer)?;
                    if bytes_read == 0 {
                        break;
                    }
                    writer.write_all(&buffer[..bytes_read])?;
                    if let (Some(service_id), Some(log_sink)) =
                        (service_id.as_deref(), log_sink.as_ref())
                    {
                        log_sink.publish(service_id, stream, &buffer[..bytes_read]);
                    }
                }
                writer.flush()
            })();
            if let (Some(service_id), Some(log_sink)) = (service_id.as_deref(), log_sink.as_ref()) {
                log_sink.close_stream(service_id, stream);
            }
            result
        })?;
    Ok(LogThread { path, handle })
}

#[derive(Debug)]
pub(crate) struct RotatingLogWriter {
    pub(crate) path: PathBuf,
    file: Option<File>,
    bytes: u64,
}

impl RotatingLogWriter {
    pub(crate) fn open(path: &Path) -> io::Result<Self> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut writer = Self {
            path: path.to_owned(),
            file: None,
            bytes: fs::metadata(path).map_or(0, |metadata| metadata.len()),
        };
        if writer.bytes >= MAX_LOG_BYTES {
            writer.rotate()?;
        } else {
            writer.open_active()?;
        }
        Ok(writer)
    }

    fn open_active(&mut self) -> io::Result<()> {
        self.file = Some(
            OpenOptions::new()
                .create(true)
                .append(true)
                .open(&self.path)?,
        );
        self.bytes = fs::metadata(&self.path).map_or(0, |metadata| metadata.len());
        Ok(())
    }

    fn rotate(&mut self) -> io::Result<()> {
        self.file.take();
        let oldest = generation_path(&self.path, LOG_GENERATIONS);
        if oldest.exists() {
            fs::remove_file(oldest)?;
        }
        for generation in (1..LOG_GENERATIONS).rev() {
            let source = generation_path(&self.path, generation);
            if source.exists() {
                fs::rename(source, generation_path(&self.path, generation + 1))?;
            }
        }
        if self.path.exists() {
            fs::rename(&self.path, generation_path(&self.path, 1))?;
        }
        self.bytes = 0;
        self.open_active()
    }
}

impl Write for RotatingLogWriter {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        let mut offset = 0;
        while offset < buffer.len() {
            if self.bytes >= MAX_LOG_BYTES {
                self.rotate()?;
            }
            let available = usize::try_from(MAX_LOG_BYTES - self.bytes)
                .unwrap_or(usize::MAX)
                .min(buffer.len() - offset);
            self.file
                .as_mut()
                .expect("active log file is open")
                .write_all(&buffer[offset..offset + available])?;
            self.bytes += u64::try_from(available).expect("write length fits u64");
            offset += available;
        }
        Ok(buffer.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.file.as_mut().expect("active log file is open").flush()
    }
}

fn generation_path(path: &Path, generation: usize) -> PathBuf {
    let mut value = path.as_os_str().to_os_string();
    value.push(format!(".{generation}"));
    PathBuf::from(value)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn service_log_rotates_while_output_is_streaming() {
        let directory = std::env::temp_dir().join(format!(
            "aku-supervisor-log-rotation-{}",
            std::process::id()
        ));
        fs::create_dir_all(&directory).expect("create rotation test directory");
        let path = directory.join("service.stdout.log");
        let mut writer = RotatingLogWriter::open(&path).expect("open rotating log");
        writer
            .write_all(&vec![
                b'x';
                usize::try_from(MAX_LOG_BYTES)
                    .expect("test log size fits usize")
                    + 3
            ])
            .expect("write across rotation boundary");
        writer.flush().expect("flush active log");
        drop(writer);

        assert_eq!(fs::metadata(&path).expect("active log").len(), 3);
        assert_eq!(
            fs::metadata(generation_path(&path, 1))
                .expect("first generation")
                .len(),
            MAX_LOG_BYTES
        );
        fs::remove_dir_all(directory).ok();
    }
}
