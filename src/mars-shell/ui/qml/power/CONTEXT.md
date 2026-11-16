# qml/power

`src/mars-legacy/mars_shell/panels/power/panel.py` is the spec (draw_chart, draw_bar).

- The card is 380 wide: the Python asks 360, but its wrapped rows make GTK ask for more, and 380
  was measured from today's pixels.
- The slider's change is sent after 300 ms of rest so the embedded controller isn't hammered.
- Core samples the history every 120 s; a gap of three samples (asleep or off) breaks the chart's
  line. The live reading is the chart's last point.
- The CPU line and the details topics are only read while the panel shows; the details open as
  `power.json` has them until a click here says otherwise.
- A switch shows the firmware's state, not the click: core's row decides once it answers.
- The capacity bar's notch is where charging will stop (the limit, under 100); the card shows
  through the cut.
