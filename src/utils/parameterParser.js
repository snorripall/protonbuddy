// Parameter parsing utility for Proton Buddy
// This system parses launch parameters and generates human-readable descriptions

const parameterDescriptions = {
  // GameMode parameters
  gamemoderun: "GameMode",
  "%command%": "Base command",

  // Graphics parameters
  dx11: "Direct3D 11",
  "--use-d3d11": "Direct3D 11",
  "-vulkan": "Vulkan rendering",
  "-opengl": "OpenGL rendering",

  // Window/Display parameters
  "-screen-width": (value) => `Screen width: ${value}`,
  "-screen-height": (value) => `Screen height: ${value}`,
  "-fullscreen": "Fullscreen",
  "-windowed": "Windowed",
  "-noborder": "Borderless",
  "-borderless": "Borderless",

  // Performance parameters
  "-high": "High priority",
  "-heap": (value) => `Heap: ${value}`,
  "-threads": (value) => `Threads: ${value}`,

  // Input parameters
  "-nojoy": "No joystick",
  "-useallavailablecores": "All CPU cores",

  // Video parameters
  "-novid": "No intro videos",
  "+com_skipIntroVideo": (value) => `Skip intro videos`,

  // Compatibility parameters
  "--no-sandbox": "No sandbox",
  "-no-sandbox": "No sandbox",
  "-disable-d3d11": "Disable Direct3D 11",

  // Misc parameters
  "-language": (value) => `Language: ${value}`,
  "-userdir": (value) => `User directory: ${value}`,
};

/**
 * Parse parameters string into structured array
 * @param {string} parameters - The raw parameters string
 * @returns {Array} Array of parsed parameter objects
 */
export function parseParameters(parameters) {
  if (!parameters || typeof parameters !== "string") {
    return [];
  }

  // Split parameters while preserving quoted values
  const params = splitParameters(parameters);
  const result = [];

  for (let i = 0; i < params.length; i++) {
    const param = params[i];

    if (
      param.startsWith("-") ||
      param.startsWith("--") ||
      param.startsWith("+")
    ) {
      // This is a flag/option
      const paramKey = param;
      let paramValue = null;

      // Check if next parameter is a value (doesn't start with - or +)
      if (
        i + 1 < params.length &&
        !params[i + 1].startsWith("-") &&
        !params[i + 1].startsWith("+")
      ) {
        paramValue = params[i + 1];
        i++; // Skip the value in next iteration
      }

      result.push({
        key: paramKey,
        value: paramValue,
        description: getParameterDescription(paramKey, paramValue),
      });
    } else {
      // This is a standalone command or value
      result.push({
        key: param,
        value: null,
        description: getParameterDescription(param, null),
      });
    }
  }

  return result;
}

/**
 * Get human-readable description for a parameter
 * @param {string} key - The parameter key
 * @param {string|null} value - The parameter value (if any)
 * @returns {string} Human-readable description
 */
export function getParameterDescription(key, value) {
  if (parameterDescriptions[key]) {
    if (typeof parameterDescriptions[key] === "function") {
      return parameterDescriptions[key](value);
    }
    return parameterDescriptions[key];
  }

  // Default description for unknown parameters
  if (value !== null) {
    return `Sets ${key} to ${value}`;
  }
  return `Enables ${key} option`;
}

/**
 * Generate a full description from parameters
 * @param {string} parameters - The raw parameters string
 * @returns {string} Full human-readable description in tag format
 */
export function generateParameterDescription(parameters) {
  const parsedParams = parseParameters(parameters);

  if (parsedParams.length === 0) {
    return "No special launch parameters";
  }

  // Filter out base commands and gamemode (they're implied)
  const filteredParams = parsedParams.filter(
    (param) => param.key !== "%command%" && param.key !== "gamemoderun",
  );

  if (filteredParams.length === 0) {
    return "GameMode";
  }

  const descriptions = filteredParams.map((param) => param.description);

  // Add GameMode if it was in the original parameters
  if (parsedParams.some((param) => param.key === "gamemoderun")) {
    descriptions.unshift("GameMode");
  }

  // Return as tag-like format separated by periods
  return descriptions.join(". ");
}

/**
 * Split parameters string while preserving quoted values
 * @param {string} str - The parameters string
 * @returns {Array} Array of individual parameters
 */
function splitParameters(str) {
  const result = [];
  let current = "";
  let inQuotes = false;
  let quoteChar = "";

  for (let i = 0; i < str.length; i++) {
    const char = str[i];

    if ((char === '"' || char === "'") && !inQuotes) {
      inQuotes = true;
      quoteChar = char;
      current += char;
    } else if (char === quoteChar && inQuotes) {
      inQuotes = false;
      quoteChar = "";
      current += char;
    } else if (char === " " && !inQuotes) {
      if (current.trim()) {
        result.push(current.trim());
        current = "";
      }
    } else {
      current += char;
    }
  }

  if (current.trim()) {
    result.push(current.trim());
  }

  return result;
}

// Export the parameter descriptions for reference
export { parameterDescriptions };
