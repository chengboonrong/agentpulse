cask "agentpulse" do
  version "0.0.16"
  sha256 "5f2a3e573b9a07f9b47301135a27579a08451dfd58face78671e7b443a2d0e1e"

  url "https://github.com/chengboonrong/agentpulse/releases/download/v#{version}/AgentPulse-#{version}.dmg"
  name "AgentPulse"
  desc "Monitor AI coding agents from your Mac"
  homepage "https://agentpulse.snitco.com/"

  depends_on arch: :arm64
  depends_on macos: :sonoma

  app "AgentPulse.app"
end
