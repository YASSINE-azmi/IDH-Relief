> Vendored from IDH-SMC `idh-wasm/web/shared/` at commit f0a8873. Change the modules there, then copy them here.

# Shared lab and scanner modules

`lab.js` and `scanner.js` are plain ES modules with no build step. They talk to
a *backend* object, so the same screens run on the in-browser WebAssembly
backend (`../backend-wasm.js`) or on any server that returns the same JSON.

## Backend interface

```js
{
  caps: { maxTrials, maxTrialsHighVersion, defaultVersion,
          maxTotalTrials },              // optional: a cap over the whole sweep
  encode(input, version, ecc)            // → Promise<EncodeReport>
  run(params)                            // → Promise<LabReport>
  sweep(params, param, [from, to], steps, trials, onProgress, signal)
                                         // → Promise<SweepReport>
  decodeFrame(blob)                      // → Promise<DecodeReport[]>
  decodeFiles(files)                     // → Promise<DecodeReport[]>
}
```

`onProgress` receives `{ done, total, point }` after each sweep point. When
`signal` aborts, `sweep` resolves with the points finished so far and
`cancelled: true`.

## JSON shapes

Byte arrays travel as base64 strings. Missing distortion fields take the
defaults of a clean, straight shot at 6 pixels per module.

```text
LabParams   { input: { bytes_b64 } | { rgb: { w, h, data_b64 } },
              version: 1–80 | null, ecc: "L" | "M" | "Q" | "H",
              distortion: { tilt_deg, rotate_deg, px_per_module, blur_sigma,
                            noise_sigma, salt_pepper, gradient, occlusion,
                            jpeg_quality, radial_k1 },
              seed }
LabReport   { bit_exact, input_sha256, output_sha256 | null, version, ecc,
              corrected, erasures, timings_ms: { encode, simulate, decode },
              photo: { width, height, gray_b64 } }      // at most 1600 × 1200
SweepReport { points: [{ x, successes, trials }], cancelled }
DecodeReport{ kind: "bytes" | "image", payload_sha256, version, ecc,
              corrected, erasures, ms,
              image: { w, h, data_b64 } | null,          // RGB
              bytes_b64: string | null }
EncodeReport{ version, ecc, modules, image: { width, height, gray_b64 } }
```

`bit_exact` is true only when a code was decoded and its content (the bytes,
or the image's RGB pixels) hashes to `input_sha256`. Distortion values outside
the simulator's range are rejected with an error rather than clamped.
