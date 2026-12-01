// Bundled by Modpack Studio — Headless Stat Dump Script Template
// Serializes weapon/armor stats and DamageType registry keys to `.studio/dumps/` and stops cleanly.

function modpackStudioCollectAndWrite(server) {
  const out = [];
  Ingredient.all.itemIds.forEach(id => {
    try {
      const stack = Item.of(id);
      const item = stack.item;
      if (!item) return;
      const maxDamage = item.maxDamage || 0;
      const attackDamage = typeof item.attackDamage === 'number' ? item.attackDamage : null;
      const defense = typeof item.defense === 'number' ? item.defense : null;
      const toughness = typeof item.toughness === 'number' ? item.toughness : null;
      const knockbackResistance = typeof item.knockbackResistance === 'number' ? item.knockbackResistance : null;
      if (attackDamage !== null && attackDamage > 0) {
        out.push({
          item_id: String(id),
          display_name: stack.hoverName ? String(stack.hoverName.string) : String(id),
          kind: 'weapon',
          attack_damage: attackDamage + 1,
          attack_speed: 1.6,
          durability: maxDamage > 0 ? maxDamage : null
        });
      } else if (defense !== null && defense > 0) {
        out.push({
          item_id: String(id),
          display_name: stack.hoverName ? String(stack.hoverName.string) : String(id),
          kind: 'armor',
          armor: defense,
          toughness: toughness || 0,
          knockback_resistance: knockbackResistance || 0,
          durability: maxDamage > 0 ? maxDamage : null
        });
      }
    } catch (e) {}
  });
  JsonIO.write('.studio/dumps/gear_stats.json', out);
  JsonIO.write('kubejs/exported/modpack_studio_gear.json', out);

  const dtIds = [];
  try {
    if (server && server.registryAccess) {
      const regAccess = server.registryAccess();
      const Registries = Java.loadClass('net.minecraft.core.registries.Registries');
      const regOpt = regAccess.registry(Registries.DAMAGE_TYPE);
      if (regOpt && regOpt.isPresent()) {
        const reg = regOpt.get();
        reg.keySet().forEach(k => dtIds.push(String(k)));
      }
    }
  } catch (e) {}
  if (dtIds.length > 0) {
    JsonIO.write('.studio/dumps/damage_types.json', dtIds);
    JsonIO.write('kubejs/exported/modpack_studio_damage_types.json', dtIds);
  }
  return { gearCount: out.length, damageCount: dtIds.length };
}

ServerEvents.loaded(event => {
  try {
    const marker = JsonIO.read('kubejs/exported/modpack_studio_autodump.json');
    if (marker && marker.run) {
      const res = modpackStudioCollectAndWrite(event.server);
      console.info('[MODPACK_STUDIO_DUMP_COMPLETE] gear=' + res.gearCount + ' damage=' + res.damageCount);
      try {
        if (event.server && typeof event.server.stop === 'function') {
          event.server.stop();
        } else if (event.server && typeof event.server.halt === 'function') {
          event.server.halt(false);
        }
      } catch (e) {}
    }
  } catch (e) {}
});
