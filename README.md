# Thermo.CPP — Native Workshop Management & Base Support Nesting

A native C++20 desktop application built with **Dear ImGui**, **SDL2**, **OpenGL 3**, and **SQLite3**.

---

## 1. Install Debian / Ubuntu System Dependencies

Install the C++ build toolchain, SDL2, OpenGL, SQLite3, OpenSSL, libcurl (for Have I Been Pwned password checks), and `nlohmann-json`:

```bash
sudo apt update && sudo apt install -y \
  build-essential \
  cmake \
  git \
  libsdl2-dev \
  libgl1-mesa-dev \
  libsqlite3-dev \
  libssl-dev \
  libcurl4-openssl-dev \
  nlohmann-json3-dev
```

---

## 2. Clone Dear ImGui

Clone **Dear ImGui** into the `third_party/` directory inside the project root:

```bash
mkdir -p ~/projects/thermo_cpp/third_party
cd ~/projects/thermo_cpp/third_party
git clone --depth 1 https://github.com
cd ~/projects/thermo_cpp
```

---

## 3. Configure and Compile (Release Build)

Generate the CMake build files and compile using all available CPU cores:

```bash
cd ~/projects/thermo_cpp
cmake -B build -DCMAKE_BUILD_TYPE=Release
cmake --build build -j\$(nproc)
```

---

## 4. Run the Application

Launch the compiled native binary:

```bash
cd ~/projects/thermo_cpp
./build/thermo_cpp
```

### Keyboard & Canvas Controls (Press Bed)
* **Left-Click & Drag:** Move support piece across the 100" × 46" press bed (snaps to 0.25").
* **Right-Click:** Cycle through valid Male (`M`) and Female (`F`) rail splits.
* **`R` Key (while hovering):** Rotate piece 90° (when grain lock permits).
* **Middle-Click or `Delete` / `Backspace` (while hovering):** Remove piece from the table.
