#!/bin/bash
# DevCam Linux Build Script
# Requires: Rust toolchain, FFmpeg development libraries, X11 development libraries

set -e

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PROJECT_ROOT="$(dirname "$SCRIPT_DIR")"
TARGET_DIR="$PROJECT_ROOT/target"
DIST_DIR="$PROJECT_ROOT/dist/linux"

# Colors
RED='\033[0;31m'
GREEN='\033[0;32m'
YELLOW='\033[1;33m'
CYAN='\033[0;36m'
NC='\033[0m' # No Color

echo -e "${CYAN}DevCam Linux Build Script${NC}"
echo -e "${CYAN}==========================${NC}"

# Parse arguments
RELEASE=false
CLEAN=false
PACKAGE=false

while [[ $# -gt 0 ]]; do
    case $1 in
        --release|-r)
            RELEASE=true
            shift
            ;;
        --clean|-c)
            CLEAN=true
            shift
            ;;
        --package|-p)
            PACKAGE=true
            shift
            ;;
        --help|-h)
            echo "Usage: $0 [OPTIONS]"
            echo ""
            echo "Options:"
            echo "  -r, --release    Build in release mode"
            echo "  -c, --clean      Clean build artifacts before building"
            echo "  -p, --package    Create distribution package"
            echo "  -h, --help       Show this help message"
            exit 0
            ;;
        *)
            echo -e "${RED}Unknown option: $1${NC}"
            exit 1
            ;;
    esac
done

# Check prerequisites
check_prerequisites() {
    echo -e "\n${YELLOW}Checking prerequisites...${NC}"

    # Check Rust
    if ! command -v cargo &> /dev/null; then
        echo -e "${RED}Rust/Cargo not found. Install from https://rustup.rs${NC}"
        exit 1
    fi
    echo -e "  ${GREEN}Rust: OK${NC}"

    # Check FFmpeg
    if ! command -v ffmpeg &> /dev/null; then
        echo -e "${YELLOW}Warning: FFmpeg not found in PATH. Encoding may fail at runtime.${NC}"
    else
        echo -e "  ${GREEN}FFmpeg: OK${NC}"
    fi

    # Check pkg-config (needed for linking)
    if ! command -v pkg-config &> /dev/null; then
        echo -e "${YELLOW}Warning: pkg-config not found. Build may fail.${NC}"
    else
        echo -e "  ${GREEN}pkg-config: OK${NC}"
    fi

    # Check X11 development libraries
    if ! pkg-config --exists x11 2>/dev/null; then
        echo -e "${YELLOW}Warning: X11 development libraries not found.${NC}"
        echo -e "${YELLOW}Install with: sudo apt install libx11-dev libxrandr-dev${NC}"
    else
        echo -e "  ${GREEN}X11 libs: OK${NC}"
    fi
}

# Clean build artifacts
clean_build() {
    echo -e "\n${YELLOW}Cleaning build artifacts...${NC}"

    if [ -d "$TARGET_DIR" ]; then
        rm -rf "$TARGET_DIR"
        echo -e "  ${GREEN}Removed target directory${NC}"
    fi

    if [ -d "$DIST_DIR" ]; then
        rm -rf "$DIST_DIR"
        echo -e "  ${GREEN}Removed dist directory${NC}"
    fi
}

# Build the project
build_project() {
    local is_release=$1

    echo -e "\n${YELLOW}Building DevCam...${NC}"

    cd "$PROJECT_ROOT"

    if [ "$is_release" = true ]; then
        echo -e "  ${CYAN}Building release...${NC}"
        cargo build --release
    else
        echo -e "  ${CYAN}Building debug...${NC}"
        cargo build
    fi

    echo -e "  ${GREEN}Build successful!${NC}"
}

# Run tests
run_tests() {
    echo -e "\n${YELLOW}Running tests...${NC}"

    cd "$PROJECT_ROOT"
    cargo test

    echo -e "  ${GREEN}All tests passed!${NC}"
}

# Package for distribution
package_distribution() {
    echo -e "\n${YELLOW}Packaging for distribution...${NC}"

    # Create dist directory
    mkdir -p "$DIST_DIR"

    # Check for release executable
    local exe_path="$PROJECT_ROOT/target/release/devcam"
    if [ ! -f "$exe_path" ]; then
        echo -e "${RED}Release executable not found. Run with --release first.${NC}"
        exit 1
    fi

    # Copy executable
    cp "$exe_path" "$DIST_DIR/"
    chmod +x "$DIST_DIR/devcam"
    echo -e "  ${GREEN}Copied devcam${NC}"

    # Copy assets
    if [ -d "$PROJECT_ROOT/assets" ]; then
        cp -r "$PROJECT_ROOT/assets" "$DIST_DIR/"
        echo -e "  ${GREEN}Copied assets${NC}"
    fi

    # Copy default config
    if [ -d "$PROJECT_ROOT/config" ]; then
        cp -r "$PROJECT_ROOT/config" "$DIST_DIR/"
        echo -e "  ${GREEN}Copied config${NC}"
    fi

    # Get version from Cargo.toml
    local version=$(grep '^version' "$PROJECT_ROOT/Cargo.toml" | head -1 | sed 's/.*"\(.*\)".*/\1/')
    echo "$version" > "$DIST_DIR/VERSION.txt"
    echo -e "  ${GREEN}Created VERSION.txt ($version)${NC}"

    # Create desktop entry
    cat > "$DIST_DIR/devcam.desktop" << EOF
[Desktop Entry]
Type=Application
Name=DevCam
Comment=Developer body camera - continuous screen recording with retroactive clip saving
Exec=devcam
Icon=devcam
Terminal=false
Categories=Utility;Video;AudioVideo;
StartupNotify=false
EOF
    echo -e "  ${GREEN}Created desktop entry${NC}"

    # Create install script
    cat > "$DIST_DIR/install.sh" << 'EOF'
#!/bin/bash
# DevCam Installation Script

INSTALL_DIR="/opt/devcam"
BIN_LINK="/usr/local/bin/devcam"
DESKTOP_DIR="/usr/share/applications"

echo "Installing DevCam..."

# Create install directory
sudo mkdir -p "$INSTALL_DIR"
sudo cp -r . "$INSTALL_DIR/"
sudo chmod +x "$INSTALL_DIR/devcam"

# Create symlink
sudo ln -sf "$INSTALL_DIR/devcam" "$BIN_LINK"

# Install desktop entry
if [ -d "$DESKTOP_DIR" ]; then
    sudo cp devcam.desktop "$DESKTOP_DIR/"
fi

echo "DevCam installed successfully!"
echo "Run 'devcam' to start."
EOF
    chmod +x "$DIST_DIR/install.sh"
    echo -e "  ${GREEN}Created install.sh${NC}"

    # Create tarball
    local tarball="$PROJECT_ROOT/dist/devcam-linux-$version.tar.gz"
    cd "$DIST_DIR"
    tar -czf "$tarball" *
    echo -e "  ${GREEN}Created $tarball${NC}"

    echo -e "\n${CYAN}Packaging complete!${NC}"
    echo -e "Distribution: $DIST_DIR"
}

# Main execution
check_prerequisites

if [ "$CLEAN" = true ]; then
    clean_build
fi

build_project "$RELEASE"
run_tests

if [ "$PACKAGE" = true ]; then
    if [ "$RELEASE" = false ]; then
        echo -e "${YELLOW}Packaging requires release build. Building release...${NC}"
        build_project true
    fi
    package_distribution
fi

echo -e "\n${GREEN}Build completed successfully!${NC}"
