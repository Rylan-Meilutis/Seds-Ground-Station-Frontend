// Reuse the same 2D artwork: large without video, compact beside a live camera.
window.gsProgramArt = {
  // Mode is a reported programme field, never inferred from a phase, command,
  // countdown, camera, pressure, or loadcell. Artwork is not output evidence.
  artwork(telemetry) {
    if (telemetry?.test_fire_mode === true) return {kind:'test_fire',label:'Test-fire motor stand',description:'Illustrative motor on a test stand; not ignition or flow evidence'};
    if (telemetry?.test_fire_mode === false) return {kind:'flight',label:'Flight vehicle',description:'Illustrative flight phase; not ignition or flow evidence'};
    return {kind:'unknown',label:'Vehicle mode unavailable',description:'Vehicle mode unavailable; illustration is not output evidence'};
  },
  layout(holder, inset, footer, flat, sequenceFrame = null, showEquipment = false) {
    const destination = flat ? holder : footer;
    if (inset.parentElement !== destination) {
      if (flat) destination.appendChild(inset);
      else destination.insertBefore(inset, destination.firstChild);
    }
    // Called every redraw: a write that changes nothing is skipped (it would
    // still queue a mutation and invalidate style ten times a second).
    const set = (node, key, value) => { if (node.dataset[key] !== value) node.dataset[key] = value; };
    set(holder, 'flat', String(flat));
    set(footer, 'rocketMain', String(flat));
    let equipment=inset.querySelector('#gs26-sequence-equipment');
    if(!equipment){equipment=inset.ownerDocument.createElement('section');equipment.id='gs26-sequence-equipment';equipment.setAttribute('aria-label','Programme GSE output evidence');inset.append(equipment);}
    if(equipment.hidden!==!showEquipment)equipment.hidden=!showEquipment;
    set(inset, 'equipment', String(showEquipment&&flat));
    window.GS26SequenceVisuals?.mount(equipment,sequenceFrame,{compact:!flat});
  }
};
