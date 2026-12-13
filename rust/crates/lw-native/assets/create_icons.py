import struct
import zlib

def create_png(width, height, color_bg=(0,0,0,0), color_fg=(1,1,32,255)):
    """Create a simple PNG with a lens icon."""
    # Create raw RGBA data
    img_data = bytearray()
    for y in range(height):
        img_data.append(0)  # Filter type
        for x in range(width):
            # Simple lens shape
            cx, cy = width // 2, height // 2
            dx, dy = x - cx, y - cy
            dist = (dx*dx + dy*dy)**0.5
            
            if dist < width * 0.35 and dist > width * 0.15:
                # Ring
                r, g, b, a = color_fg
            elif dist < width * 0.15:
                # Center cross
                if abs(dx) < 1 or abs(dy) < 1:
                    r, g, b, a = color_fg
                else:
                    r, g, b, a = (1, 1, 32, 64)
            else:
                r, g, b, a = color_bg
            img_data.extend([r, g, b, a])
    
    # Compress
    compressed = zlib.compress(bytes(img_data))
    
    # PNG chunks
    def chunk(tag, data):
        return struct.pack('>I', len(data)) + tag + data + struct.pack('>I', zlib.crc32(tag + data) & 0xffffffff)
    
    ihdr = struct.pack('>IIBBBBB', width, height, 8, 6, 0, 0, 0)
    idat = compressed
    iend = b''
    
    png = b'\x89PNG\r\n\x1a\n'
    png += chunk(b'IHDR', ihdr)
    png += chunk(b'IDAT', idat)
    png += chunk(b'IEND', iend)
    
    return png

# Create icons
with open('icon.png', 'wb') as f:
    f.write(create_png(64, 64))

with open('tray_icon.png', 'wb') as f:
    f.write(create_png(16, 16))

print("Icons created")
