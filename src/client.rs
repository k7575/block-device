use clap::Parser;
use std::fs::OpenOptions;
use std::io::Read;
use std::net::TcpStream;
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::io::AsRawFd;

#[derive(Parser, Debug)]
#[command(version, about, long_about = None)]
struct Args {
    #[arg(short, long, default_value = "127.0.0.1")]
    ip_server: String,
    #[arg(short, long, default_value = "10809")]
    port_server: String,
    #[arg(short, long, default_value = "/dev/nbd0")]
    dev_name: String,
}

// ONLY LINUX (x86_64)
const NBD_SET_SOCK: libc::c_ulong = 0xab00;
const NBD_SET_BLKSIZE: libc::c_ulong = 0xab01;
const NBD_SET_SIZE: libc::c_ulong = 0xab02;
const NBD_DO_IT: libc::c_ulong = 0xab03;
const NBD_CLEAR_SOCK: libc::c_ulong = 0xab04;
const NBD_SET_SIZE_BLOCKS: libc::c_ulong = 0xab07;

fn main() -> std::io::Result<()> {
    let args = Args::parse();

    let server_address = format!("{}:{}", args.ip_server.as_str(), args.port_server.as_str());

    let size_bytes: u64 = 64 * 1024 * 1024; // 64 МБ
    let block_size: u64 = 512;

    println!("Connecting to NBD {}...", server_address);
    let mut client_stream = TcpStream::connect(server_address)?;

    // Clean Oldstyle
    let mut handshake_buf = [0u8; 152];
    client_stream.read_exact(&mut handshake_buf)?;
    println!("NBD Handshake received and cleared from buffer.");

    let sock_fd = client_stream.as_raw_fd();

    println!("Open {}...", args.dev_name.as_str());
    let nbd_dev = OpenOptions::new()
        .read(true)
        .write(true)
        .custom_flags(libc::O_NONBLOCK) // avoid deadlock ioctl
        .open(args.dev_name.as_str())?;
    let dev_fd = nbd_dev.as_raw_fd();

    unsafe {
        let blksize_arg = block_size as libc::c_ulong;
        if libc::ioctl(dev_fd, NBD_SET_BLKSIZE, blksize_arg) < 0 {
            eprintln!("Error NBD_SET_BLKSIZE: {}", std::io::Error::last_os_error());
        }

        let blocks_count = size_bytes / block_size;
        let blocks_arg = blocks_count as libc::c_ulong;

        if libc::ioctl(dev_fd, NBD_SET_SIZE, blocks_arg) < 0 {
            eprintln!("Error NBD_SET_SIZE: {}", std::io::Error::last_os_error());
        }

        if libc::ioctl(dev_fd, NBD_SET_SIZE_BLOCKS, blocks_arg) < 0 {
            eprintln!(
                "Error NBD_SET_SIZE_BLOCKS: {}",
                std::io::Error::last_os_error()
            );
        }

        let sock_arg = sock_fd as libc::c_int;
        if libc::ioctl(dev_fd, NBD_SET_SOCK, sock_arg) < 0 {
            eprintln!("Error NBD_SET_SOCK: {}", std::io::Error::last_os_error());
        }

        println!("Device {} configured successfully.", args.dev_name.as_str());
        println!("Starting ioctl(NBD_DO_IT)... [Thread locked, transmitting]");

        // thread blocking
        let res = libc::ioctl(dev_fd, NBD_DO_IT);
        if res < 0 {
            eprintln!(
                "ioctl(NBD_DO_IT) error: {}",
                std::io::Error::last_os_error()
            );
        }
        libc::ioctl(dev_fd, NBD_CLEAR_SOCK);
    }

    println!("Device NBD disconnected.");
    Ok(())
}
