try {
  const theme = localStorage.getItem('geomera-theme');
  if (theme === 'light' || theme === 'dark') document.documentElement.dataset.theme = theme;
} catch {
  // The system preference remains available when storage is disabled.
}
