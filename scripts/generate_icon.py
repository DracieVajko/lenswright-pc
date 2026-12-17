#!/usr/bin/env python3
"""
Generate Lenswright icon (SVG + PNG) programmatically.
Creates a modern lens/aperture icon representing 'Lenswright' - lens + write.
"""
import svgwrite
from pathlib import Path
import subprocess
import sys

def create_svg_icon(size=512):
    """Create Lenswright icon as SVG."""
    dwg = svgwrite.Drawing(size=(size, size), viewBox=f"0 0 {size} {size}")
    
    # Colors - modern dark theme with accent
    bg_color = "#0d0d1a"          # Deep navy/black
    lens_outer = "#1a1a3a"        # Dark lens body
    lens_inner = "#0a0a22"        # Inner lens
    aperture = "#00d4aa"          # Teal/cyan accent - "wright" green-teal
    aperture_glow = "#00ffcc"     # Brighter glow
    highlight = "#2a2a5a"         # Subtle highlight
    text_color = "#e8e8f0"        # Light text
    
    # Background circle
    dwg.add(dwg.circle(center=(size/2, size/2), r=size/2 - 4, 
                       fill=bg_color, stroke=highlight, stroke_width=2))
    
    # Lens outer ring
    ring_r = size * 0.38
    dwg.add(dwg.circle(center=(size/2, size/2), r=ring_r, 
                       fill=lens_outer, stroke=aperture, stroke_width=3))
    
    # Lens inner (glass)
    glass_r = ring_r * 0.72
    glass_grad = dwg.defs.add(svgwrite.gradients.RadialGradient(
        center=(0.5, 0.5), radius=0.7,
        id="glassGrad"))
    glass_grad.add_stop_color(0, "#151540")
    glass_grad.add_stop_color(1, "#050520")
    dwg.add(dwg.circle(center=(size/2, size/2), r=glass_r, 
                       fill="url(#glassGrad)"))
    
    # Aperture blades (6 blades) - the "aperture" of a lens
    num_blades = 6
    aperture_r = glass_r * 0.85
    for i in range(num_blades):
        angle = i * 360 / num_blades - 30  # offset for symmetry
        angle_rad = angle * 3.14159 / 180
        next_angle_rad = (angle + 360/num_blades) * 3.14159 / 180
        
        # Blade as curved polygon
        cx, cy = size/2, size/2
        r1 = aperture_r * 0.35
        r2 = aperture_r * 0.95
        
        points = [
            (cx + r1 * 3.14159/180 * 0, cy),  # center-ish
        ]
        # Create blade shape
        blade = dwg.polygon([
            (cx, cy),
            (cx + r1 * 0.707, cy + r1 * 0.707),
            (cx + r2 * 0.707, cy + r2 * 0.707),
        ], fill=aperture, opacity=0.9)
        # Actually, let's use a simpler approach - rotated rectangles for blades
    
    # Simpler: draw 6 aperture blades as rotated shapes
    for i in range(6):
        angle = i * 60 - 30
        # Create blade as a path
        blade_path = f"""
            M {size/2} {size/2}
            L {size/2 + glass_r * 0.3} {size/2}
            A {glass_r * 0.9} {glass_r * 0.9} 0 0 1 
              {size/2 + glass_r * 0.9 * 0.5} {size/2 + glass_r * 0.9 * 0.866}
            L {size/2 + glass_r * 0.3 * 0.5} {size/2 + glass_r * 0.3 * 0.866}
            Z
        """
        # Use transform for rotation
        g = dwg.g(transform=f"rotate({i * 60 - 30}, {size/2}, {size/2})")
        g.add(dwg.path(d=blade_path.strip(), fill=aperture, opacity=0.85))
        dwg.add(g)
    
    # Central aperture opening (hexagon)
    hex_r = glass_r * 0.25
    hex_points = []
    for i in range(6):
        a = i * 60 * 3.14159 / 180 - 3.14159/6
        x = size/2 + hex_r * 3.14159/180 * 0  # will calc properly
        # Actually compute properly
    # Let's just draw a hexagon
    hex_pts = []
    for i in range(6):
        a = i * 60 * 3.14159 / 180 - 30 * 3.14159 / 180
        x = size/2 + hex_r * (3.14159/180 * 0)  # placeholder
    # Proper hexagon:
    hex_pts = []
    for i in range(6):
        a = i * 60 * 3.14159 / 180 - 3.14159/6
        x = size/2 + hex_r * (1 if a == 0 else 0)  # wrong
    
    # Let me just do this properly
    cx, cy = size/2, size/2
    hex_pts = [(cx + hex_r * (3.14159/180 * 0), cy + hex_r * 0)]
    # Use math properly
    import math
    hex_pts = []
    for i in range(6):
        a = i * 2 * math.pi / 6 - math.pi/6
        x = cx + hex_r * math.cos(a)
        y = cy + hex_r * math.sin(a)
        hex_pts.append((x, y))
    
    dwg.add(dwg.polygon(hex_pts, fill="#050515", stroke=aperture, stroke_width=2))
    
    # "L" monogram in center (for Lenswright)
    # Draw "L" as simple path
    l_size = hex_r * 0.7
    l_path = f"""
        M {cx - l_size/2} {cy - l_size/2}
        L {cx - l_size/2} {cy + l_size/2}
        L {cx + l_size/2} {cy + l_size/2}
    """
    dwg.add(dwg.path(d=l_path.strip(), stroke=aperture_glow, stroke_width=max(2, size/128), 
                     fill="none", stroke_linecap="round", stroke_linejoin="round"))
    
    # Subtle glow ring around aperture
    dwg.add(dwg.circle(center=(size/2, size/2), r=aperture_r + 4,
                       fill="none", stroke=aperture, stroke_width=1, opacity=0.3))
    
    return dwg


def create_simple_svg(size=512):
    """Simpler, more reliable SVG generation using basic shapes."""
    import math
    
    dwg = svgwrite.Drawing(size=(size, size), viewBox=f"0 0 {size} {size}")
    
    # Colors
    bg = "#0d0d1a"
    lens_dark = "#151535"
    lens_glass = "#0a0a25"
    aperture_color = "#00d4aa"  # Teal - "wright"
    glow_color = "#00ffcc"
    highlight = "#252550"
    
    cx = cy = size / 2
    
    # Background
    dwg.add(dwg.rect((0, 0), (size, size), fill=bg))
    
    # Outer ring
    outer_r = size * 0.42
    dwg.add(dwg.circle((cx, cy), outer_r, fill="#0d0d1a", stroke="#252550", stroke_width=2))
    
    # Lens body
    lens_r = size * 0.36
    dwg.add(dwg.circle((cx, cy), lens_r, fill="#151535", stroke="#00d4aa", stroke_width=3))
    
    # Lens glass
    glass_r = lens_r * 0.75
    # Glass gradient
    grad = dwg.defs.add(svgwrite.gradients.RadialGradient(
        cx="50%", cy="50%", r="70%", id="glassGrad"))
    grad.add_stop_color(0, "#181840")
    grad.add_stop_color(1, "#050520")
    dwg.add(dwg.circle((cx, cy), glass_r, fill="url(#glassGrad)"))
    
    # Aperture blades (6) - rotated
    blade_r_outer = glass_r * 0.92
    blade_r_inner = glass_r * 0.28
    for i in range(6):
        angle = i * 60
        # Blade as triangle sector
        points = []
        for r, a_offset in [(blade_r_inner, -25), (blade_r_outer, -25), 
                             (blade_r_outer, 25), (blade_r_inner, 25)]:
            a = math.radians(angle + a_offset)
            points.append((cx + r * math.cos(a), cy + r * math.sin(a)))
        dwg.add(dwg.polygon(points, fill="#00d4aa", opacity=0.85,
                           transform=f"rotate({angle}, {cx}, {cy})"))
    
    # Central hexagon aperture
    hex_r = glass_r * 0.22
    hex_pts = []
    for i in range(6):
        a = i * 2 * math.pi / 6 - math.pi/6
        x = cx + hex_r * math.cos(a)
        y = cy + hex_r * math.sin(a)
        hex_pts.append((cx + hex_r * math.cos(a), cy + hex_r * math.sin(a)))
    dwg.add(dwg.polygon(hex_pts, fill="#050515", stroke="#00d4aa", stroke_width=2))
    
    # "L" monogram in center
    l_size = hex_r * 0.65
    l_path = f"M {cx - l_size/2} {cy - l_size/2} L {cx - l_size/2} {cy + l_size/2} L {cx + l_size/2} {cy + l_size/2}"
    dwg.add(dwg.path(d=l_path, stroke="#00ffcc", stroke_width=max(2, size/160), 
                     fill="none", stroke_linecap="round", stroke_linejoin="round"))
    
    # Outer glow ring
    dwg.add(dwg.circle((cx, cy), size * 0.44, fill="none", 
                       stroke="#00d4aa", stroke_width=1, opacity=0.25))
    
    return dwg


def render_pngs(svg_path, sizes=[16, 32, 48, 64, 128, 256, 512]):
    """Create simplified PNGs using PIL directly (no Cairo/Inkscape needed)."""
    import math
    try:
        from PIL import Image, ImageDraw
        for s in sizes:
            out = svg_path.with_suffix(f".{s}.png")
            img = Image.new('RGBA', (s, s), (13, 13, 26, 255))  # bg #0d0d1a
            draw = ImageDraw.Draw(img)
            
            cx = cy = s // 2
            # Colors
            bg = (13, 13, 26)
            lens_dark = (21, 21, 53)
            aperture = (0, 212, 170)
            glow = (0, 255, 204)
            highlight = (37, 37, 80)
            
            # Draw lens circle
            lens_r = int(s * 0.36)
            draw.ellipse([cx-lens_r, cy-lens_r, cx+lens_r, cy+lens_r], 
                        fill=lens_dark, outline=(0,212,170), width=max(2, s//128))
            
            # Central hexagon aperture
            hex_r = int(s * 0.08)
            hex_pts = []
            for i in range(6):
                a = i * 2 * math.pi / 6 - math.pi/6
                x = cx + int(hex_r * math.cos(a))
                y = cy + int(hex_r * math.sin(a))
                hex_pts.append((x, y))
            draw.polygon(hex_pts, fill=(5,5,21), outline=(0,212,170), width=max(2, s//256))
            
            # "L" monogram in center
            l_size = int(s * 0.05)
            # L shape: vertical line + bottom horizontal
            lx = cx - l_size//2
            ly = cy - l_size//2
            draw.line([(lx, ly), (lx, cy + l_size//2), (cx + l_size//2, cy + l_size//2)], 
                     fill=(0,255,204), width=max(2, s//160), joint="curve")
            
            # Outer glow ring
            outer_r = int(s * 0.42)
            draw.ellipse([cx-outer_r, cy-outer_r, cx+outer_r, cy+outer_r], 
                        outline=(0,212,170), width=max(1, s//512))
            
            img.save(str(out))
            print(f"Created {out}")
        return True
    except Exception as e:
        print(f"PIL rendering failed: {e}")
    return False


def create_ico(png_dir, sizes=[16, 32, 48, 64, 128, 256]):
    """Create Windows .ico from PNGs."""
    try:
        from PIL import Image
        images = []
        for s in sizes:
            p = png_dir / f"icon.{s}.png"
            if p.exists():
                images.append(Image.open(p))
        if images:
            ico_path = png_dir / "lenswright.ico"
            images[0].save(ico_path, format="ICO", sizes=[(img.width, img.height) for img in images])
            print(f"Created {ico_path}")
            return True
    except ImportError:
        print("PIL not available for .ico creation")
    return False


def main():
    out_dir = Path(__file__).parent.parent / "assets" / "icon"
    out_dir.mkdir(parents=True, exist_ok=True)
    
    svg_path = out_dir / "lenswright.svg"
    
    print("Generating Lenswright icon...")
    dwg = create_simple_svg(512)
    dwg.saveas(str(svg_path))
    print(f"SVG saved to {svg_path}")
    
    # Generate PNGs
    render_pngs(svg_path)
    
    # Create .ico for Windows
    create_ico(Path(svg_path).parent)
    
    print("Done!")


if __name__ == "__main__":
    main()