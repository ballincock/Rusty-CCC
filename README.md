# Rusty-CCC
A hybrid Desktop/Web application for CCC, written in Rust & Javascript

winget install -e --id CaddyServer.Caddy --accept-package-agreements --accept-source-agreements

>Start Instructions
>
> Stop-Process -Name thermo_rs -Force -ErrorAction SilentlyContinue
>
> caddy start --config C:\xampp\htdocs\thermo.rs\Caddyfile (change to directory on actual server)
>
> cargo build --release
>
> .\target\release\thermo_rs.exe
