(function () {
  "use strict";
  function cmp(a, b) {
    const an = a === null || a === undefined || a === "";
    const bn = b === null || b === undefined || b === "";
    if (an && bn) return 0;
    if (an) return 1;
    if (bn) return -1;
    if (typeof a === "boolean" && typeof b === "boolean") return a === b ? 0 : (a ? 1 : -1);
    if (typeof a === "number" && typeof b === "number") return a - b;
    return String(a).localeCompare(String(b), undefined, { numeric: true, sensitivity: "base" });
  }

  function sortHeader(label, active, asc, onToggle) {
    const th = document.createElement("th");
    th.textContent = label + (active ? (asc ? " ▲" : " ▼") : "");
    th.className = "sortable";
    th.setAttribute("tabindex", "0");
    th.setAttribute("aria-sort", active ? (asc ? "ascending" : "descending") : "none");
    th.addEventListener("click", onToggle);
    th.addEventListener("keydown", ev => {
      if (ev.key === "Enter" || ev.key === " ") {
        ev.preventDefault();
        onToggle();
      }
    });
    return th;
  }

  if (typeof window !== "undefined") {
    window.DtTable = { cmp, sortHeader };
  }
})();
