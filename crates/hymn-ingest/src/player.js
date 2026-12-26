// Plays the notes of a review page. Times are in whole notes.
(() => {
  const player = document.querySelector(".player");
  const { voices, quartersPerMinute } = JSON.parse(player.querySelector(".notes").textContent);
  const ends = voices.flatMap((voice) => voice.notes.map(([start, length]) => start + length));
  const end = Math.max(0, ...ends);
  const speed = player.querySelector(".speed");
  const switches = [...player.querySelectorAll("input")];
  let audio = null;
  let run = null; // What sounds now: { startedAt, from, perWhole, master, gains, tones }.

  const place = () => run.from + Math.max(0, audio.currentTime - run.startedAt) / run.perWhole;

  const stop = () => {
    if (!run) return;
    run.master.gain.setTargetAtTime(0, audio.currentTime, 0.01);
    for (const tone of run.tones) tone.stop(audio.currentTime + 0.1);
    run = null;
  };

  const play = (from) => {
    audio ??= new AudioContext();
    audio.resume();
    stop();
    const perWhole = (4 * 60) / (quartersPerMinute * Number(speed.value));
    const startedAt = audio.currentTime + 0.1;
    const master = audio.createGain();
    master.connect(audio.destination);
    const tones = [];
    const gains = voices.map((voice, i) => {
      const gain = audio.createGain();
      gain.gain.value = switches[i].checked ? 1 : 0;
      gain.connect(master);
      for (const [start, length, key] of voice.notes) {
        if (start + length <= from) continue;
        const on = startedAt + Math.max(0, start - from) * perWhole;
        const off = startedAt + (start + length - from) * perWhole;
        // A short gap, so that a repeated note is heard as two.
        const release = Math.max(on + 0.02, off - 0.05);
        const tone = audio.createOscillator();
        const shape = audio.createGain();
        tone.type = "triangle";
        tone.frequency.value = 440 * 2 ** ((key - 69) / 12);
        shape.gain.setValueAtTime(0, on);
        shape.gain.linearRampToValueAtTime(0.2, on + 0.015);
        shape.gain.setTargetAtTime(0.12, on + 0.015, 0.3);
        shape.gain.setTargetAtTime(0, release, 0.015);
        tone.connect(shape).connect(gain);
        tone.start(on);
        tone.stop(off + 0.05);
        tones.push(tone);
      }
      return gain;
    });
    run = { startedAt, from, perWhole, master, gains, tones };
  };

  player.querySelector(".play").addEventListener("click", () => play(0));
  player.querySelector(".stop").addEventListener("click", stop);
  speed.addEventListener("change", () => {
    if (run && place() < end) play(place());
  });
  switches.forEach((box, i) =>
    box.addEventListener("change", () => {
      if (run) run.gains[i].gain.setTargetAtTime(box.checked ? 1 : 0, audio.currentTime, 0.01);
    }),
  );
})();
