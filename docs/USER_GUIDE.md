# User guide

IDH Relief Cards runs on one laptop. You make cards in a web page that only this laptop can open, print them, and read them back from a photo or the webcam. Nothing is sent over a network.

## Start

```sh
idh-relief serve --operation my-operation
```

The program prints a link and opens it in your browser. The link carries a key made at each start, so open that link and not just the address. If the page says "Not connected", restart the program and use the new link. Press Ctrl+C to stop.

`--operation` names the *operation folder*, which holds everything for one deployment. It is created if it doesn't exist. Useful options: `--port 7900` if the default port 7878 is taken, and `--no-browser`.

| In the operation folder | What it holds |
|---|---|
| `operation.json` | the operation's name, issuer and public key |
| `private.key` | the private key, encrypted with your passphrase |
| `cards/` | the scanned cards, each still sealed |
| `issued/` | ids and issue times of the cards made here; nothing personal |

Back up this folder. Without `private.key` and its passphrase, nobody can read the cards.

## Operation and keys

1. On the **Operation** tab, enter the operation's name and the issuer (your team, clinic or shelter), and select **Save**. The issuer is printed on every card made from then on. Only Western European letters (such as é, ñ and ü) can be printed: others, such as Turkish ş, Polish ł or non-Latin scripts, print as question marks, although the sealed record keeps them.
2. Choose a passphrase of at least 8 characters and create the keys. **It can't be recovered**: write it down and store it apart from the laptop.
3. **Unlock** the keys to read cards, and **Lock** them when you step away. The keys are also locked when the program stops. Making cards needs only the public key, so it works while locked.

### Several laptops

A laptop that only issues cards doesn't need the private key. On the main laptop, choose **Export public key**; on the other one, start a new operation and use **Import a public key file**. Cards made there can be read only where the private key is. Check that the file comes from your own main laptop: cards sealed to someone else's key can be read by them and not by you.

To read cards on a second laptop, copy the whole operation folder there.

## Make and print a card

On the **Cards** tab, choose the kind of card, fill it in, and select **Make card**.

- **Person** cards carry identity, medical and triage details and one image, either a portrait or a medical image.
- **Household** cards carry a location, the members, injuries and needs, and can also carry one image. Select **Add member** for each person; the age can be left out. If you don't choose a group, the form stores a person or member under 18 as a child and anyone else as an adult.

| Tier | Image | Read with |
|---|---|---|
| Standard | portrait in color, 64 px (56 or 48 px if needed) | webcam or photo |
| Full | medical image in grayscale, 96 px (80 or 64 px if needed), or a portrait that doesn't fit a Standard card | photo |

Choose a PNG or JPEG file of at most 12 MB and 8,192 pixels per side. Images are cropped to a square and scaled down before they are stored; what is stored comes back exactly. If an image doesn't fit, the page suggests the Full tier, or a card without an image.

Then choose **Download PDF**. The page shows the code, the card's short id (such as `P-7K2Q…`), its type, the issuer, and the triage color band if there is one. No name or other medical detail is printed in readable form. PDFs are kept only until the program stops, so download each one before that.

### When the facts change

A card can't be updated. Make a new one, then collect and destroy the old card: the new card gets its own id, and the scanned-card list shows both as separate entries, without a warning. Compare the issue times if both turn up.

### Printing

- Print at **100 %** ("Actual size"), never "Fit to page". Pages are A5 for smaller codes and A4 for larger ones.
- Use a laser printer or a good inkjet, black ink, on matte white paper. Avoid glossy lamination, which reflects light.
- Leave the white border around the code clear: no stamps, staples or tape.
- Scan one printed card before you hand out a batch.

## Scan cards

On the **Scan** tab, either:

- **Upload photos.** You can choose several JPEG or PNG files at once, up to 63 MB together and 8,192 pixels per side. iPhones may save HEIC photos, which can't be read: set the camera to "Most Compatible", or convert them to JPEG. Photos that give no card are listed under **Photos to check** with the reason. Hold the phone above the card so the whole code and its white border fill most of the picture, in focus, without glare. Copy the original file from the phone; messaging apps shrink photos, and a dense card may then not be readable. Moderate tilt and some dirt or damage are fine.
- **Start camera.** Hold a Standard card still in front of an autofocus webcam until the code is found. If there is no camera, upload a photo instead.

The scanned cards are stored sealed, even while the keys are locked. Unlock the keys to read them:

- A card scanned several times is listed once, with each time it was seen.
- Cards that share an id are listed together, the newest first. Cards made with this version always get their own id, so treat a shared id with suspicion: a forged card with a later issue time is shown as the newest, without a warning.
- **Duplicate id** means two different cards have the same id and issue time. Both are shown: compare them, because one may be a forgery.
- **Location conflict** means household cards that share an id give positions more than 100 m apart.
- **Unreadable cards** were made for another operation's key, or were changed.

The list records each photo's file name, so rename photos whose names describe a person. **Clear list** deletes every scanned card from this laptop for good.

## The lab

The **Lab** tab shows how much damage a code survives. Enter a text or an image, set the tilt, blur, noise, covered area and so on, and select **Run**. The result says *bit-exact* only when the decoded content is identical to the input. **Run sweep** repeats the test over a range of one value (up to 500 trials in total, shared between the points) and draws the success rate. Use made-up data: the lab doesn't encrypt anything, and doesn't store anything either.

## Command line

| Command | What it does |
|---|---|
| `idh-relief keygen --operation <folder>` | create the keys |
| `idh-relief make-card --operation <folder> --record person.json --image face.jpg --out card.pdf` | make a card (`--tier full` for a Full card); the image is stored as a portrait, so use the web page for medical images |
| `idh-relief scan --operation <folder> photo1.jpg photo2.jpg` | add photos to the scanned-card list |
| `idh-relief read --operation <folder> photo.jpg` | print one card's record as JSON, without its image |
| `idh-relief lab params.json` | run one lab trial and print its report as JSON |

A record file looks like this. Fields you leave out stay empty, except that a missing `group` means `Adult` whatever the age, and a misspelled field is an error:

```json
{ "Person": { "name": "Amina Haddad", "age": 34, "allergies": "penicillin",
              "triage": { "category": "Delayed", "note": "left arm" } } }
```

```json
{ "Household": { "location_hint": "Block C", "members": [{ "name": "Omar", "age": 8, "group": "Child" }] } }
```

A household record can also hold `"gps": [33.57, -7.59]` (latitude, longitude), `"injured": [1, 0, 0]` (minor, serious, critical), `"trapped": 2`, and `"needs"`, the sum of: water 1, food 2, medicine 4, insulin 8, dialysis 16, oxygen 32, baby supplies 64, shelter 128, mobility aid 256, other 512.

Record files and photos of people are personal data in readable form: delete them once the card is made.

A lab parameters file names the content (`bytes_b64`, in base64), the error-correction level (`L`, `M`, `Q` or `H`) and the damage; `version` can be 1 to 80, or `null` for the smallest that fits:

```json
{ "input": { "bytes_b64": "aGVsbG8=" }, "version": null, "ecc": "M", "distortion": { "tilt_deg": 20, "blur_sigma": 1.0 }, "seed": 1 }
```

Commands that need the passphrase read it from the `IDH_RELIEF_PASSPHRASE` environment variable or ask for it (the typed text is visible).

`read` prints personal data to the terminal. Don't redirect it to a file, which would leave that data unencrypted on disk.
