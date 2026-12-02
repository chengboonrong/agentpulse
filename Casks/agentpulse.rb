cask "agentpulse" do
  version "0.0.11"
  sha256 "68e3e3749c4c7191352bec5cffd632c91682211077b717d74fb521e17cedd8d6"

  url "https://github.com/chengboonrong/agentpulse/releases/download/v#{version}/AgentPulse-#{version}.dmg"
  name "AgentPulse"
  desc "Monitor AI coding agents from your Mac"
  homepage "https://agentpulse.snitco.com/"

  depends_on arch: :arm64
  depends_on macos: :sonoma

  app "AgentPulse.app"
end
