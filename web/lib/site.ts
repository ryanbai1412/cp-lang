export const site = {
  name: "CP Lang",
  github: "https://github.com/ryanbai1412/cp-lang",
};

export const navLinks = [
  { text: "Learn", url: "/learn" },
  { text: "Docs", url: "/docs" },
  // Fetch the workspace and its backup validator only on navigation.
  { text: "Playground", url: "/play", prefetch: false },
  { text: "Problems", url: "/corpus" },
  { text: "Tools", url: "/tools" },
  { text: "Performance", url: "/performance" },
  { text: "Install", url: "/setup" },
];
