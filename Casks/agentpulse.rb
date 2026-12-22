cask "agentpulse" do
  version "0.0.18"
  sha256 "aa84f9e27ccd706e24a48ca86516634a02de3168ca5ee4c581074c701c352d63"

  url "https://github.com/chengboonrong/agentpulse/releases/download/v#{version}/AgentPulse-#{version}.dmg"
  name "AgentPulse"
  desc "Monitor AI coding agents from your Mac"
  homepage "https://agentpulse.snitco.com/"

  depends_on arch: :arm64
  depends_on macos: :sonoma

  app "AgentPulse.app"
end
