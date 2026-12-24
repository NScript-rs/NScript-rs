// SPDX-License-Identifier: GPL-2.0-or-later
// Plays the sound that the worker mixes, on the audio thread of the browser. The worker sends
// pieces through a port and hears how much was played, so that it can send more in time.

/** Blocks of 128 frames between two reports. */
const REPORT = 6;

class Speaker extends AudioWorkletProcessor {
  constructor() {
    super();
    this.pieces = [];
    this.at = 0;
    this.played = 0;
    this.gaps = 0;
    this.blocks = 0;
    this.port.onmessage = ({ data }) => {
      this.worker = data;
      this.worker.onmessage = (event) => this.pieces.push(event.data);
    };
  }

  process(_inputs, [[left, right]]) {
    let done = 0;
    while (done < left.length && this.pieces.length) {
      const piece = this.pieces[0];
      const count = Math.min(left.length - done, piece.length / 2 - this.at);
      for (let i = 0; i < count; i += 1) {
        left[done + i] = piece[2 * (this.at + i)];
        if (right) right[done + i] = piece[2 * (this.at + i) + 1];
      }
      done += count;
      this.at += count;
      if (2 * this.at === piece.length) {
        this.pieces.shift();
        this.at = 0;
      }
    }
    this.played += done;
    if (done < left.length) this.gaps += 1;
    this.blocks += 1;
    if (this.worker && this.blocks % REPORT === 0) {
      this.worker.postMessage([this.played, this.gaps]);
    }
    return true;
  }
}

registerProcessor('speaker', Speaker);
