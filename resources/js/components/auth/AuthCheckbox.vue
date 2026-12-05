<script setup lang="ts">
import { useScreen } from '../../composables/useScreen'
import { useModel } from '../../composables/useModel'
import InputError from '../ui/InputError.vue'

/** The default theme's checkbox bound to a screen property. */
const props = withDefaults(defineProps<{ name: string; label?: string }>(), { label: '' })

const screen = useScreen()
const model = useModel<boolean>(props.name)
</script>

<template>
    <div class="mt-auto flex h-full">
        <div class="relative my-auto flex items-start">
            <div class="flex h-6 items-center">
                <input
                    :id="name"
                    v-model="model"
                    type="checkbox"
                    class="text-brand-primary focus:ring-brand-border h-4 w-4 rounded-sm border border-gray-300"
                />
            </div>
            <div class="ml-3 text-sm leading-6">
                <label :for="name" class="font-medium text-gray-900">{{ label }}</label>
            </div>
        </div>

        <InputError :messages="screen.errors.value[name] ?? null" class="mt-2" />
    </div>
</template>
