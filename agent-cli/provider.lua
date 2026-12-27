-- Lets fnox (https://fnox.jdx.dev) read keys from Vault Desktop. Set it up with: vault-agent fnox-setup
-- The value of a secret is an item's reference, like 0b1c.../password. The app asks before it gives anything.
local cmd = require("fnox.cmd")
local json = require("fnox.json")

local function agent(ctx)
  return ctx.options.program or (ctx.plugin_dir .. "\\vault-agent.exe")
end
local function read(ctx, refs)
  local args = { agent(ctx), "fnox-read" }
  for _, ref in ipairs(refs) do args[#args + 1] = ref end
  local r = cmd.run(args)
  if not r.ok then error((r.stderr:gsub("%s+$", "")), 0) end
  return json.decode(r.stdout).values
end

return {
  get = function(ctx, ref) return read(ctx, { ref })[ref] end,
  get_batch = read,
  test = function(ctx) cmd.exec({ agent(ctx), "find" }) end,
}
