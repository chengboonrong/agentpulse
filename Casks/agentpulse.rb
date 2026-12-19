cask "agentpulse" do
  version "0.0.17"
  sha256 "4b92e2e845e670734c74f74ae7ba79e9c1fa15ec3337b530509147abc3405be0"

  url "https://github.com/chengboonrong/agentpulse/releases/download/v#{version}/AgentPulse-#{version}.dmg"
  name "AgentPulse"
  desc "Monitor AI coding agents from your Mac"
  homepage "https://agentpulse.snitco.com/"

  depends_on arch: :arm64
  depends_on macos: :sonoma

  app "AgentPulse.app"
end
