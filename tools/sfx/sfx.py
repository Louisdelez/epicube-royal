# Prépare les sons du jeu : les WAV (armes, rechargements) sont convertis en PCM mono
# 16 bits 44,1 kHz, coupés au début du son et raccourcis ; les Ogg sont copiés tels quels
# (le jeu les décode). Écrit aussi la table Rust.
import subprocess, sys, os, wave, struct, shutil
snd, out, table = sys.argv[1], sys.argv[2], sys.argv[3]
G = snd + "/guns/x/Prepared SFX Library/"
I = snd + "/kimpact/x/Audio/"
R = snd + "/krpg/x/Audio/"
U = snd + "/kui/x/Audio/"
L = snd + "/reload/"
# (son, fichiers, durée max en secondes, vitesse de lecture)
PICKS = [
    ("Rifle", [G + "AR-15/D_32P.wav"], 1.3, 1.0),
    ("Shotgun", [G + "Nova/O_21P.wav"], 1.8, 1.0),
    ("Smg", [G + "PPSh/P_30P.wav"], 1.0, 1.0),
    ("Minigun", [G + "Carl Gustav M45/G_31P.wav"], 0.9, 1.0),
    ("Pistol", [G + "Walther PPQ/X_39P.wav"], 1.2, 1.0),
    ("Sniper", [G + "Mosin Nagant/M_21P.wav"], 2.0, 1.0),
    # Pas d'explosion dans ces banques : un tir de fusil de chasse ralenti.
    ("Explosion", [G + "Mossberg/N_30P.wav"], 2.4, 0.42),
    ("Swing", [R + "knifeSlice.ogg", R + "knifeSlice2.ogg"], 0, 1),
    ("PickHit", [I + "impactMining_000.ogg", I + "impactMining_001.ogg", I + "impactMining_002.ogg"], 0, 1),
    ("PlaceWood", [I + "impactWood_medium_000.ogg", I + "impactWood_medium_001.ogg", I + "impactWood_medium_002.ogg"], 0, 1),
    ("PlaceBrick", [I + "impactPlate_heavy_000.ogg", I + "impactPlate_heavy_001.ogg", I + "impactPlate_heavy_002.ogg"], 0, 1),
    ("PlaceMetal", [I + "impactMetal_medium_000.ogg", I + "impactMetal_medium_001.ogg", I + "impactMetal_medium_002.ogg"], 0, 1),
    ("Break", [I + "impactWood_heavy_000.ogg", I + "impactWood_heavy_001.ogg", I + "impactWood_heavy_002.ogg"], 0, 1),
    ("EditTile", [U + "tick_001.ogg", U + "tick_002.ogg"], 0, 1),
    ("EditConfirm", [U + "confirmation_001.ogg"], 0, 1),
    ("Step", [I + f"footstep_concrete_00{i}.ogg" for i in range(5)], 0, 1),
    ("Jump", [R + "cloth1.ogg"], 0, 1),
    ("Land", [I + "impactSoft_heavy_000.ogg", I + "impactSoft_heavy_001.ogg"], 0, 1),
    ("Pickup", [U + "pluck_001.ogg"], 0, 1),
    ("Chest", [R + "doorOpen_1.ogg"], 0, 1),
    ("AmmoBox", [R + "metalLatch.ogg"], 0, 1),
    ("Reload", [L + "assaultriflereload1_0.wav"], 2.0, 1.0),
    ("ReloadPistol", [L + "gunreload1.wav"], 2.0, 1.0),
    ("ReloadShotgun", [L + "shotguncock_0.wav"], 1.0, 1.0),
    ("Empty", [R + "metalClick.ogg"], 0, 1),
    ("Hit", [U + "select_001.ogg"], 0, 1),
    ("Headshot", [U + "glass_001.ogg"], 0, 1),
    ("Kill", [U + "confirmation_002.ogg"], 0, 1),
    ("Hurt", [I + "impactPunch_heavy_000.ogg", I + "impactPunch_heavy_001.ogg"], 0, 1),
    ("Heal", [U + "maximize_001.ogg"], 0, 1),
    ("Click", [U + "click_001.ogg"], 0, 1),
    ("Swap", [R + "beltHandle1.ogg", R + "clothBelt.ogg"], 0, 1),
]
def wav_to_pcm(src, dst, dur, speed):
    tmp = snd + "/tmpwav/t.wav"
    r = subprocess.run(["afconvert", "-f", "WAVE", "-d", "LEI16@44100", "-c", "1", src, tmp], capture_output=True)
    if r.returncode != 0:
        return False
    w = wave.open(tmp, "rb")
    n = w.getnframes()
    data = list(struct.unpack("<%dh" % n, w.readframes(n)))
    w.close()
    peak = max(1, max(abs(v) for v in data))
    # Début du son : premier échantillon au-dessus de 4 % de la crête, moins 2 ms.
    start = next((i for i, v in enumerate(data) if abs(v) > peak * 0.04), 0)
    data = data[max(0, start - 88):]
    if speed != 1.0:
        m = int(len(data) / speed)
        res = []
        for i in range(m):
            x = i * speed
            a = int(x)
            b = min(a + 1, len(data) - 1)
            res.append(int(data[a] + (data[b] - data[a]) * (x - a)))
        data = res
    data = data[: int(dur * 44100)]
    fade = min(len(data), 11025)
    for i in range(fade):
        k = len(data) - fade + i
        data[k] = int(data[k] * (1.0 - i / fade))
    open(dst, "wb").write(struct.pack("<%dh" % len(data), *data))
    return True
rows = []
for name, files, dur, speed in PICKS:
    for k, f in enumerate(files):
        if not os.path.exists(f):
            print("ABSENT", f); continue
        if f.endswith(".ogg"):
            base = f"{name.lower()}_{k}.ogg"
            shutil.copyfile(f, out + "/" + base)
        else:
            base = f"{name.lower()}_{k}.pcm"
            if not wav_to_pcm(f, out + "/" + base, dur, speed):
                print("ECHEC", f); continue
        rows.append((name, base, os.path.getsize(out + "/" + base)))
with open(table, "w") as t:
    t.write("// Fichier généré par le script de conversion des sons. Chaque entrée : (son, enregistrement).\n")
    t.write("// .pcm : mono 16 bits 44,1 kHz ; .ogg : Ogg Vorbis, décodé au lancement.\n")
    t.write("pub static FILES: &[(Sfx, &[u8])] = &[\n")
    for name, base, _ in rows:
        t.write(f'    (Sfx::{name}, include_bytes!("../assets/sfx/{base}")),\n')
    t.write("];\n")
print(len(rows), "fichiers,", sum(r[2] for r in rows) // 1024, "Ko")
