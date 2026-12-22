// Vendored from IDH-SMC idh-wasm/web/shared/image.js at commit 62ad7f8; change it there, then copy it here.
// Small helpers shared by the demo pages: base64 and drawing images.

/** Base64 of a byte array (chunked, so large photos don't overflow the stack). */
export function toBase64(bytes) {
  let s = '';
  for (let i = 0; i < bytes.length; i += 0x8000) {
    s += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
  }
  return btoa(s);
}

/** Bytes of a base64 string. */
export function fromBase64(b64) {
  return Uint8Array.from(atob(b64), (c) => c.charCodeAt(0));
}

/** Draws 8-bit gray pixels (base64) on a canvas, resizing it to fit. */
export function drawGray(canvas, width, height, grayB64) {
  const gray = fromBase64(grayB64);
  const rgba = new Uint8ClampedArray(width * height * 4);
  for (let i = 0; i < gray.length; i++) {
    rgba.set([gray[i], gray[i], gray[i], 255], i * 4);
  }
  canvas.width = width;
  canvas.height = height;
  canvas.getContext('2d').putImageData(new ImageData(rgba, width, height), 0, 0);
}

/** Draws 8-bit RGB pixels (base64) on a canvas, resizing it to fit. */
export function drawRgb(canvas, width, height, rgbB64) {
  const rgb = fromBase64(rgbB64);
  const rgba = new Uint8ClampedArray(width * height * 4);
  for (let i = 0, j = 0; i < rgb.length; i += 3, j += 4) {
    rgba.set([rgb[i], rgb[i + 1], rgb[i + 2], 255], j);
  }
  canvas.width = width;
  canvas.height = height;
  canvas.getContext('2d').putImageData(new ImageData(rgba, width, height), 0, 0);
}

/**
 * Reads an image file as `{ w, h, data_b64 }` RGB, scaled so its long side
 * is at most `maxSide` pixels (codes hold small images).
 */
export async function fileToRgb(file, maxSide) {
  const bmp = await createImageBitmap(file);
  const scale = Math.min(1, maxSide / Math.max(bmp.width, bmp.height));
  const w = Math.max(1, Math.round(bmp.width * scale));
  const h = Math.max(1, Math.round(bmp.height * scale));
  const canvas = new OffscreenCanvas(w, h);
  const ctx = canvas.getContext('2d');
  ctx.drawImage(bmp, 0, 0, w, h);
  bmp.close();
  const rgba = ctx.getImageData(0, 0, w, h).data;
  const rgb = new Uint8Array(w * h * 3);
  for (let i = 0, j = 0; i < rgba.length; i += 4, j += 3) {
    rgb[j] = rgba[i];
    rgb[j + 1] = rgba[i + 1];
    rgb[j + 2] = rgba[i + 2];
  }
  return { w, h, data_b64: toBase64(rgb) };
}

/** A photo or video frame as 8-bit gray pixels: `{ w, h, gray }`. */
export async function toGray(source) {
  const bmp = await createImageBitmap(source);
  const { width: w, height: h } = bmp;
  const ctx = new OffscreenCanvas(w, h).getContext('2d');
  ctx.drawImage(bmp, 0, 0);
  bmp.close();
  const rgba = ctx.getImageData(0, 0, w, h).data;
  const gray = new Uint8Array(w * h);
  for (let i = 0, j = 0; j < gray.length; i += 4, j++) {
    // Same integer weights as the crate's rgb_to_luma.
    gray[j] = (77 * rgba[i] + 150 * rgba[i + 1] + 29 * rgba[i + 2]) >> 8;
  }
  return { w, h, gray };
}
