<script setup lang="ts">
import { useScreen } from '../../composables/useScreen'
import { useModel } from '../../composables/useModel'
import InputLabel from '../ui/InputLabel.vue'
import InputError from '../ui/InputError.vue'

/**
 * The default theme's select bound to
 * a screen property, for the profile's language and locale forms.
 */
const props = withDefaults(defineProps<{ name: string; label?: string; options?: Array<{ value: string | number; label: string }> }>(), {
    label: '',
    options: () => [],
})

const screen = useScreen()
const model = useModel<string>(props.name)
</script>

<template>
    <div>
        <InputLabel :for="name" :value="label" />
        <select
            :id="name"
            v-model="model"
            class="focus:ring-brand-border block h-8 w-full appearance-none rounded-lg border border-zinc-200 border-b-zinc-300/80 bg-white py-1 ps-3 pe-3 text-base leading-[1.375rem] text-zinc-700 placeholder-zinc-400 shadow-xs focus:ring-2 focus:ring-offset-2 focus:outline-none disabled:border-b-zinc-200 disabled:text-zinc-500 disabled:placeholder-zinc-400/70 disabled:shadow-none sm:text-sm"
        >
            <option v-for="option in options" :key="option.value" :value="option.value">{{ option.label }}</option>
        </select>
        <InputError :messages="screen.errors.value[name] ?? null" class="mt-2" />
    </div>
</template>
