const required = ["DISCORD_APP_ID", "DISCORD_BOT_TOKEN", "DISCORD_GUILD_ID"];
for (const name of required) {
  if (!process.env[name]) throw new Error(`Missing ${name}`);
}

const commands = [
  { name: "krillion", description: "Open today's official Krillion game" },
  {
    name: "submit-score",
    description: "Submit your copied Krillion result to today's leaderboard",
    options: [
      {
        type: 3,
        name: "result",
        description: "Paste the complete three-line Krillion result",
        required: true,
        max_length: 500,
      },
    ],
  },
  { name: "leaderboard", description: "Show today's player-reported scores" },
  { name: "history", description: "Show your recent submitted scores" },
];

const url = `https://discord.com/api/v10/applications/${process.env.DISCORD_APP_ID}/guilds/${process.env.DISCORD_GUILD_ID}/commands`;
for (const command of commands) {
  const response = await fetch(url, {
    method: "POST",
    headers: {
      Authorization: `Bot ${process.env.DISCORD_BOT_TOKEN}`,
      "Content-Type": "application/json",
    },
    body: JSON.stringify(command),
  });
  if (!response.ok) {
    throw new Error(`Registering /${command.name} failed (${response.status}): ${await response.text()}`);
  }
  console.log(`Registered /${command.name}`);
}

const existing = await fetch(url, {
  headers: { Authorization: `Bot ${process.env.DISCORD_BOT_TOKEN}` },
});
if (!existing.ok) {
  throw new Error(`Could not inspect existing commands (${existing.status}): ${await existing.text()}`);
}
for (const command of await existing.json()) {
  if (command.name !== "wordle") continue;
  const removed = await fetch(`${url}/${command.id}`, {
    method: "DELETE",
    headers: { Authorization: `Bot ${process.env.DISCORD_BOT_TOKEN}` },
  });
  if (!removed.ok) {
    throw new Error(`Removing legacy /wordle failed (${removed.status}): ${await removed.text()}`);
  }
  console.log("Removed legacy /wordle");
}
