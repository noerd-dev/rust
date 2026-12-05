import type { Component } from 'vue'
import { fields } from '../../runtime/registry'
import type { FieldEntry } from './types'

/**
 * The Vue component of an include-kind field — the client mirror of
 * ThemeElementResolver: the server render target first
 * (`themes::compact.input` → `noerd::themes.compact.input`, a module's own
 * target such as `customer::fields.foo`), then the element of the field's theme,
 * of the default theme, and finally a component registered for the YAML type
 * (`fields.register('myType', …)`).
 */
export function fieldCandidates(entry: Pick<FieldEntry, 'target' | 'element' | 'theme' | 'type'>): string[] {
    const candidates: string[] = []
    const target = entry.target ?? ''
    const themed = /^themes::([^.]+)\.(.+)$/.exec(target)

    if (themed) {
        candidates.push(`noerd::themes.${themed[1]}.${themed[2]}`)
    }
    if (target) {
        candidates.push(target)
        const [namespace, path] = target.includes('::') ? target.split('::') : ['', target]
        if (namespace) {
            candidates.push(`${namespace}::${path.replace(/^components\./, '')}`)
        }
    }
    if (entry.element) {
        candidates.push(`noerd::themes.${entry.theme}.${entry.element}`, `noerd::themes.default.${entry.element}`)
    }
    if (entry.type) {
        candidates.push(entry.type)
    }

    return candidates
}

export function resolveFieldComponent(entry: Pick<FieldEntry, 'target' | 'element' | 'theme' | 'type'>): Component | undefined {
    for (const key of fieldCandidates(entry)) {
        const component = fields.get(key)
        if (component) {
            return component
        }
    }

    return fields.get('noerd::themes.default.input')
}
