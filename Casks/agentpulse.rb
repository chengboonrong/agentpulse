cask "agentpulse" do
  version "0.0.13"
  sha256 "b656a69f66c9a77aeea00f229eb6f0e394d55a796cab85631b79aac6a18e11f4"

  url "https://github.com/chengboonrong/agentpulse/releases/download/v#{version}/AgentPulse-#{version}.dmg"
  name "AgentPulse"
  desc "Monitor AI coding agents from your Mac"
  homepage "https://agentpulse.snitco.com/"

  depends_on arch: :arm64
  depends_on macos: :sonoma

  app "AgentPulse.app"
end
