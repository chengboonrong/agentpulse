cask "agentpulse" do
  version "0.0.19"
  sha256 "2cc701f95ef034f776946b4e29fa3559ae1af9c0dc998acd56ecd39dfe24f5cc"

  url "https://github.com/chengboonrong/agentpulse/releases/download/v#{version}/AgentPulse-#{version}.dmg"
  name "AgentPulse"
  desc "Monitor AI coding agents from your Mac"
  homepage "https://agentpulse.snitco.com/"

  depends_on arch: :arm64
  depends_on macos: :sonoma

  app "AgentPulse.app"
end
