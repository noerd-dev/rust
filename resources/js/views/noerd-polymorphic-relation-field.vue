<script setup lang="ts">
import { computed } from 'vue'
import { useScreen } from '../composables/useScreen'
import { fields } from '../runtime/registry'

/**
 * The single polymorphic relation field screen (noerd::noerd-polymorphic-relation-field). Its markup
 * lives in the theme templates (`fields/themes/{theme}/polymorphic-relation-field.vue`),
 * picked on the server (`props.template`, ThemeElementResolver::resolveRelationTemplate():
 * the theme's template, the default theme's as fallback).
 */
const screen = useScreen()
const template = computed(() => {
    const themed = /^themes::([^.]+)\.(.+)$/.exec(String(screen.props.value.template ?? ''))
    const key = themed ? `noerd::themes.${themed[1]}.${themed[2]}` : null

    return (key ? fields.get(key) : undefined) ?? fields.get('noerd::themes.default.polymorphic-relation-field')
})
</script>

<template>
    <component :is="template" />
</template>
