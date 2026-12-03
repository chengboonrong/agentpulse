cask "agentpulse" do
  version "0.0.12"
  sha256 "9d4dad3b6a02533f73a1e7e18f2ac3c0e08a178b70ddcb2b6c1d714ae32c9bf6"

  url "https://github.com/chengboonrong/agentpulse/releases/download/v#{version}/AgentPulse-#{version}.dmg"
  name "AgentPulse"
  desc "Monitor AI coding agents from your Mac"
  homepage "https://agentpulse.snitco.com/"

  depends_on arch: :arm64
  depends_on macos: :sonoma

  app "AgentPulse.app"
end
