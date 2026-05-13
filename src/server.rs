use clap::Parser;
use std::io::{Read, Write};
use std::net::TcpListener;

#[derive(Parser, Debug)]
#[command(version, about, long_about = None)]
struct Args {
    #[arg(short, long, default_value = "127.0.0.1")]
    ip: String,
    #[arg(short, long, default_value = "10809")]
    port: String,
}

const NBD_MAGIC: &[u8; 8] = b"NBDMAGIC";
const NBD_OLD_HANDSHAKE: &[u8; 8] = b"\x00\x00\x42\x02\x81\x86\x12\x53";
const NBD_CMD_READ: u32 = 0;
const NBD_CMD_WRITE: u32 = 1;
const NBD_CMD_DISC: u32 = 2;

fn main() -> std::io::Result<()> {
    let args = Args::parse();

    let size_bytes: u64 = 64 * 1024 * 1024; // example 64 MB

    let listener = TcpListener::bind(format!("{}:{}", args.ip.as_str(), args.port.as_str()))?;
    println!(
        "NBD listen on {}...",
        format!("{}:{}", args.ip.as_str(), args.port.as_str())
    );

    let (mut stream, addr) = listener.accept()?;
    println!("Connected client: {}", addr);

    // init (Oldstyle)
    stream.write_all(NBD_MAGIC)?;
    stream.write_all(NBD_OLD_HANDSHAKE)?;
    stream.write_all(&size_bytes.to_be_bytes())?;
    stream.write_all(&[0u8; 4])?; // flags
    stream.write_all(&[0u8; 124])?; // padding
    stream.flush()?;

    // memory storage
    let mut ram_disk = vec![0u8; size_bytes as usize];
    let mut request_header = [0u8; 28];
    let mut reply_header = [0u8; 16];

    loop {
        if stream.read_exact(&mut request_header).is_err() {
            println!("Client disconnected");
            break;
        }

        let magic = u32::from_be_bytes(request_header[0..4].try_into().unwrap());
        let command = u32::from_be_bytes(request_header[4..8].try_into().unwrap());
        let handle = &request_header[8..16];
        let offset = u64::from_be_bytes(request_header[16..24].try_into().unwrap()) as usize;
        let length = u32::from_be_bytes(request_header[24..28].try_into().unwrap()) as usize;

        if magic != 0x25609513 {
            eprintln!("Bad magic from client");
            break;
        }

        match command {
            NBD_CMD_READ => {
                reply_header[0..4].copy_from_slice(&0x67446698u32.to_be_bytes());
                reply_header[4..8].copy_from_slice(&0u32.to_be_bytes());
                reply_header[8..16].copy_from_slice(handle);

                stream.write_all(&reply_header)?;
                stream.write_all(&ram_disk[offset..offset + length])?;
                stream.flush()?;
            }
            NBD_CMD_WRITE => {
                let mut data_buf = vec![0u8; length];
                stream.read_exact(&mut data_buf)?;

                ram_disk[offset..offset + length].copy_from_slice(&data_buf);

                reply_header[0..4].copy_from_slice(&0x67446698u32.to_be_bytes());
                reply_header[4..8].copy_from_slice(&0u32.to_be_bytes());
                reply_header[8..16].copy_from_slice(handle);

                stream.write_all(&reply_header)?;
                stream.flush()?;
            }
            NBD_CMD_DISC => {
                println!("Disconnect");
                break;
            }
            _ => {
                reply_header[0..4].copy_from_slice(&0x67446698u32.to_be_bytes());
                reply_header[4..8].copy_from_slice(&22u32.to_be_bytes()); // EINVAL
                reply_header[8..16].copy_from_slice(handle);
                stream.write_all(&reply_header)?;
                stream.flush()?;
            }
        }
    }
    Ok(())
}
