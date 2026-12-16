cask "agentpulse" do
  version "0.0.15"
  sha256 "fa8aa45a280fd788d19483209dfd2c3f1bc0efed60f0f299d4069e9c18d90cf9"

  url "https://github.com/chengboonrong/agentpulse/releases/download/v#{version}/AgentPulse-#{version}.dmg"
  name "AgentPulse"
  desc "Monitor AI coding agents from your Mac"
  homepage "https://agentpulse.snitco.com/"

  depends_on arch: :arm64
  depends_on macos: :sonoma

  app "AgentPulse.app"
end
