// Ferdium runs this inside each of its services (setup.sh links it in as every recipe's
// user.js). Ferdium sends every notification as itself; this puts the service's name
// ahead of the title, joined by an invisible separator (U+2063), and mars-shell's
// notifications show that name as the app (panels/notifications/model.py, VIA).
module.exports = (service, user) => {
  const name = service?.recipe?.name;
  if (!name || !user?.recipe?.onNotify) return;
  user.recipe.onNotify((n) => ({
    ...n,
    title: `${name}\u2063${typeof n.title === "string" ? n.title : ""}`,
  }));
};
